"""Read-only artifact/JSON audit. Never invokes setup, a prover or a verifier."""
from pathlib import Path
from collections import Counter, defaultdict
import csv
import hashlib
import json
import math

BASE = Path('/home/codex/work/evm-message-proof-artifacts')
CONTROLS = BASE / 'storage-access-controls'
MEASURED = BASE / 'storage-access-measured'
OUT = BASE / 'storage-access-independent-audit'
MARKER = 0x45564D4D53475031
M = 52
MASK = (1 << 64) - 1


def load(path):
    return json.loads(Path(path).read_text())


def file_record(path):
    path = Path(path)
    with path.open('rb') as f:
        digest = hashlib.file_digest(f, 'sha256').hexdigest()
    return dict(path=str(path), bytes=path.stat().st_size, sha256=digest)


def write_json(name, value):
    (OUT / name).write_text(json.dumps(value, indent=2) + '\n')


def write_csv(name, rows):
    with (OUT / name).open('w', newline='') as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def word(value):
    return sum(x << (64 * i) for i, x in enumerate(value))


def limbs(value):
    return [(value >> (64 * i)) & MASK for i in range(4)]


def boundaries(claim):
    """Independent literal packet construction; no saved boundary is an input."""
    a = claim['admission']
    run, gen = a['run'], a['generation']
    inp, e = a['input'], a['environment']
    size = len(inp['bytes'])
    auth = [89, run, gen, a['initial_clock'], {'call': 0, 'create': 1}[a['kind']]]
    auth += a['caller'] + a['target'] + a['value']
    auth += [a['gas'], inp['owner'], inp['offset'], size]
    env = [90, run]
    values = [a['caller'] + [0], e['gas_price'], e['coinbase'] + [0],
              e['timestamp'], e['block_number'], e['previous_randao'],
              e['gas_limit'], e['chain_id'], e['base_fee'], e['blob_base_fee'],
              [len(e['blob_hashes']), 0, 0, 0]]
    for v in values:
        env += v
    aux = [[101, 0, ns, run, gen] for ns in (12, 13, 14)]
    owners = a['warm_accounts']
    assert len({tuple(v) for v in owners}) == len(owners)
    for owner in sorted(owners, key=lambda v: tuple(reversed(v))):
        aux.append([101, 1, 14, run, gen] + owner + [0] * 4)
    slots = a['warm_slots']
    assert len({tuple(v['owner'] + v['slot']) for v in slots}) == len(slots)
    for item in sorted(slots, key=lambda v: tuple(reversed(v['owner'])) + tuple(reversed(v['slot']))):
        aux.append([101, 1, 13, run, gen] + item['owner'] + item['slot'])
    position = 0
    while position < size:
        address = inp['offset'] + position
        offset = address % 32
        n = min(32 - offset, size - position)
        data = bytearray(32)
        data[offset:offset + n] = bytes(inp['bytes'][position:position + n])
        aux.append([101, 2, run, inp['owner'], address // 32] + limbs(int.from_bytes(data, 'big')))
        position += n
    block_number = word(e['block_number'])
    hashes = {word(v['number']): v['hash'] for v in e['block_hashes']}
    assert len(hashes) == len(e['block_hashes'])
    for distance in range(1, min(block_number, 256) + 1):
        number = block_number - distance
        aux.append([101, 3, 18, run] + limbs(number) + hashes.get(number, [0] * 4))
    for i, value in enumerate(e['blob_hashes']):
        aux.append([101, 3, 19, run, i, 0, 0, 0] + value)
    initial = [auth, env] + aux
    initial.append([100, run, gen] + claim['old_root'] + claim['new_root'])
    initial.append([27, claim['initial_next_owner']])
    s = claim['expected']['summary']
    final = [[95, run, s['status'], s['unused_gas'], s['refund_bits'], s['output_size']]
             + s['output_hash'] + [s['log_count']]]
    for event in claim['expected']['events']:
        final.append([96, run, event['index']] + event['address'] + [event['topic_count']]
                     + [v for topic in event['topics'] for v in topic]
                     + [event['data_length']] + event['data_hash'])
    final.append([27, claim['final_next_owner']])
    return initial, final


# direction, width, fixed tuple coordinates, in the fixed source schema order.
SCHEMAS = [
    (0, 2, {0: 27}), (0, 19, {0: 89}), (0, 46, {0: 90}),
    (0, 11, {0: 100}), (0, 5, {0: 101, 1: 0}),
    (0, 12, {0: 101, 1: 1, 2: 14, 8: 0, 9: 0, 10: 0, 11: 0}),
    (0, 12, {0: 101, 1: 1, 2: 13}), (0, 9, {0: 101, 1: 2}),
    (0, 12, {0: 101, 1: 3}), (1, 2, {0: 27}),
    (1, 11, {0: 95}), (1, 28, {0: 96}),
]


def statement_and_frames(claim, frames):
    n = len(frames)
    counts = [len(v) for v in frames] + [1] + [0] * len(SCHEMAS)
    extended = frames + [[[0]]] + [[] for _ in SCHEMAS]
    ro = []
    initial, final = boundaries(claim)
    for direction, rows in enumerate((initial, final)):
        for t in rows:
            matches = [i for i, (d, width, fixed) in enumerate(SCHEMAS)
                       if direction == d and len(t) == width
                       and all(t[k] == v for k, v in fixed.items())]
            assert len(matches) == 1
            schema = matches[0]
            fixed = SCHEMAS[schema][2]
            counts[n + 1 + schema] += 1
            address = len(ro)
            extended[n + 1 + schema].append([address] + [v for k, v in enumerate(t) if k not in fixed])
            padded = t + [0] * (M - len(t))
            ro.append([direction] + padded[:6] + [MARKER] + padded[6:])
    statement = dict(counts=counts, public_input=[], initial_ram=[], final_ram=[],
                     read_once=ro, log_inv_rate=1)
    return statement, extended, initial, final


def intervals(start, end):
    while start < end:
        trailing = 64 if start == 0 else (start & -start).bit_length() - 1
        b = min((end - start).bit_length() - 1, trailing)
        yield start, b
        start += 1 << b


def ceil_log(n):
    return (n - 1).bit_length() if n else 0


def merged(ranges):
    out = []
    for lo, hi in sorted(set(ranges)):
        if out and lo <= out[-1][1]:
            out[-1][1] = max(out[-1][1], hi)
        else:
            out.append([lo, hi])
    return out


def reconstruct_header(header, frames):
    """Count/width-derived pack replay, conditional on inferred view partition.

    No compiled shape is loaded. The Boolean/native split is inferred from the
    saved header's local extent, checked against every frame width and shared
    consistently across all cases. This limitation is explicit in the report.
    """
    groups = defaultdict(list)
    for t in header['tiles']:
        groups[t['component']].append(t)
    assert set(groups) == {i for i, v in enumerate(frames) if v}
    partitions, native_ids, tiles = {}, [], []
    for c, rows in enumerate(frames):
        if not rows:
            continue
        W = len(rows[0])
        assert all(len(row) == W for row in rows)
        local = merged([(t['local']['offset'], t['local']['offset'] + (1 << t['local']['free_bits']))
                        for t in groups[c]])
        if W == 50 and local == [[0, 1600], [2048, 3648], [4096, 5696]]:
            native_ids.append(c)
            partitions[c] = 'keccak'
            ranges = [(4096, 1600, 6), (2048, 1600, 6), (0, 1600, 6)]
        else:
            assert len(local) == 1 and local[0][0] == 0
            delta = local[0][1] - W
            assert delta >= 0 and delta % 63 == 0
            p = delta // 63
            assert 0 <= p <= W
            partitions[c] = p
            ranges = [(0, 64 * p, 6), (64 * p, W - p, 0)]
        blocks = [b for b in reversed(range(len(rows).bit_length())) if len(rows) >> b & 1]
        for start, length, shift in ranges:
            first = len(tiles)
            for b in blocks:
                for x, a in intervals(start >> shift, (start + length) >> shift):
                    tiles.append(dict(component=c, instance_bits=b,
                                      local=dict(offset=x << shift, free_bits=a + shift),
                                      source_offset=0))
            tiles[first:] = sorted(tiles[first:], key=lambda t: (t['local']['offset'], -t['instance_bits']))
    def word_log(t):
        p = partitions[t['component']]
        bit = p == 'keccak' or t['local']['offset'] < 64 * p
        return t['local']['free_bits'] + t['instance_bits'] - 6 * bit
    tiles.sort(key=lambda t: -word_log(t))
    total = 0
    for t in tiles:
        t['source_offset'] = total << 6
        total += 1 << word_log(t)
    expected = dict(word_bits=ceil_log(total),
                    instance_bits=max(ceil_log(len(v)) for v in frames),
                    tiles=tiles, final_times=[])
    assert expected == header
    return total, partitions, native_ids


OUT.mkdir(exist_ok=True)
frozen = load(CONTROLS / 'frozen-provenance.json')
manifest = load(CONTROLS / 'manifest.json')
report = load(MEASURED / 'report.json')
runs = load(MEASURED / 'runs.json')
validation = load(MEASURED / 'validation.json')
assert report['runs'] == runs and report['validation'] == validation
assert report['manifest'] == manifest
assert report['program_id'] == manifest['program_id'] == frozen['program_id']
assert manifest['source_components'] == frozen['source_components'] == 985
assert report['profile'] == dict(boolean='Ordinary', chunk_bits=8, x_max=24, y_max=24, z_max=16)
assert report['protocol_version'] == 14 and report['log_inv_rate'] == 1
assert len(runs) == 37 and len(validation) == len(manifest['cases']) == 12
assert all(r['accepted'] is True and r['changed_statement_rejected'] is True for r in runs)

frozen_rows = []
for expected in frozen['frozen_files']:
    actual = file_record(expected['path'])
    assert actual == expected, (actual, expected)
    frozen_rows.append(dict(**actual, matches_frozen=True))
assert len(frozen_rows) == 69

build_path = BASE / 'storage-control-harness/build-manifest.json'
build = load(build_path)
assert build['source_commit'] == '73870a75ed506d76e104d8141cb7045d5756cd7c'
build_rows = []
for expected in [build['executable']] + list(build['libraries'].values()) + build['harness_sources']:
    actual = file_record(expected['path'])
    assert actual == expected
    build_rows.append(dict(**actual, matches_build_manifest=True))

labels = [c['label'] for c in manifest['cases']]
assert len(set(labels)) == 12
schedule = [('warmup', labels[0])]
schedule += [(f'round{round_ + 1}', labels[(at + round_) % 12])
             for round_ in range(3) for at in range(12)]
assert [(r['round'], r['label']) for r in runs] == schedule

proof_rows, case_rows, partitions_all = [], [], {}
proofs_by_case = defaultdict(list)
for case, checked in zip(manifest['cases'], validation):
    label = case['label']
    assert checked['label'] == label
    claim = load(case['claim'])
    witness = load(case['witness'])
    assert witness['claim'] == claim
    assert len(witness['frames']) == 985
    statement, frames, initial, final = statement_and_frames(claim, witness['frames'])
    assert statement == load(MEASURED / f'{label}-statement.json')
    assert initial == checked['validation']['initial_boundary']
    assert final == checked['validation']['final_boundary']
    assert sum(map(len, witness['frames'])) == checked['validation']['total_visits']
    assert sum(sum(map(len, v)) for v in witness['frames']) == checked['validation']['witness_words']
    assert len(statement['counts']) == checked['all_components'] == 998
    assert len(statement['read_once']) == checked['public_rows'] == 31
    header = load(MEASURED / f'{label}-header.json')
    packed, partitions, native_ids = reconstruct_header(header, frames)
    for c, partition in partitions.items():
        assert c not in partitions_all or partitions_all[c] == partition
        partitions_all[c] = partition
    assert native_ids == [977]
    F = len(frames[native_ids[0]])
    assert F == checked['validation']['keccak_permutations']
    assert packed == checked['packed_words']
    assert packed == sum(sum(map(len, v)) for v in frames) + 25 * F
    assert checked['validation'] == case['metadata']['report']
    assert checked['execution_gas'] == case['metadata']['gas_charged']
    assert checked['unused_gas'] == claim['expected']['summary']['unused_gas']
    assert checked['admitted_gas'] - checked['unused_gas'] == checked['execution_gas']
    row = dict(label=label, source_visits=checked['validation']['total_visits'],
               adapter_visits=sum(statement['counts'][985:]), public_rows=len(statement['read_once']),
               packed_words=packed, tiles=len(header['tiles']), word_bits=header['word_bits'],
               instance_bits=header['instance_bits'], native_keccak=F,
               claim_sha256=file_record(case['claim'])['sha256'],
               statement_sha256=file_record(MEASURED / f'{label}-statement.json')['sha256'],
               header_sha256=file_record(MEASURED / f'{label}-header.json')['sha256'])
    case_rows.append(row)

by_label = {r['label']: r for r in case_rows}
for run in runs:
    label, round_ = run['label'], run['round']
    path = MEASURED / f'{round_}-{label}-proof.bin'
    record = file_record(path)
    data = path.read_bytes()
    assert record['bytes'] == run['proof_bytes']
    c = by_label[label]
    stack = max(c['word_bits'], 16)
    lane_words = 1 << (stack - 6)
    pcs = dict(header_word_bits=c['word_bits'], header_domain_words=1 << c['word_bits'],
               pcs_stack_log=stack, pcs_domain_words=1 << stack, initial_folding_factor=6,
               lane_words=lane_words, written_lanes=data[-1], written_words=data[-1] * lane_words)
    assert run['pcs'] == pcs
    assert data[-1] == math.ceil(c['packed_words'] / lane_words)
    assert run['prove_ms'] > 0 and run['verify_ms'] > 0
    proof_rows.append(dict(label=label, round=round_, **record,
                           accepted_reported=run['accepted'],
                           changed_statement_rejected_reported=run['changed_statement_rejected']))
    proofs_by_case[label].append(data)
assert len(list(MEASURED.glob('*-proof.bin'))) == 37
for c in case_rows:
    samples = proofs_by_case[c['label']]
    assert len(samples) == (4 if c['label'] == labels[0] else 3)
    assert all(data == samples[0] for data in samples[1:])
    c['proof_bytes'] = len(samples[0])
    c['proof_sha256'] = hashlib.sha256(samples[0]).hexdigest()
    c['same_bytes_measured_rounds'] = True
assert len({c['proof_sha256'] for c in case_rows}) == 12

write_csv('frozen-files.csv', frozen_rows)
write_csv('build-files.csv', build_rows)
write_csv('proof-files.csv', proof_rows)
write_csv('cases.csv', case_rows)
inputs = [file_record(p) for p in [CONTROLS / 'frozen-provenance.json', CONTROLS / 'manifest.json',
                                  MEASURED / 'report.json', MEASURED / 'runs.json',
                                  MEASURED / 'validation.json', build_path]]
audit = dict(
    scope='Read-only independent artifact/hash/JSON audit; no setup, prover or verifier invocation.',
    result='PASS', source_commit=build['source_commit'], program_id=report['program_id'],
    profile=report['profile'], protocol_version=14, source_components=985, complete_components=998,
    audited_runs=37, accepted_flags=37, changed_statement_rejected_flags=37,
    cases=12, measured_samples_per_case=3, warmup_samples=1,
    exact_within_case_proof_bytes=True, warmup_equals_first_case_measured_proof=True,
    unique_proof_hashes=12, frozen_files_matching=69,
    build_manifest_files_matching=len(build_rows), statements_reconstructed_from_claim_and_counts=12,
    public_boundaries_reconstructed=12, packing_headers_reconstructed_conditionally=12,
    packed_words_reconciled_including_native_midpoints=12,
    native_keccak_component=977, public_ro_tuple_width=54, inputs=inputs, cases_detail=case_rows,
    caveats=[
        'Verification outcomes are audited saved harness flags, not independent cryptographic reverification in this task.',
        'The negative check flips first read_once row coordinate1: the public packet tag89 becomes88. It is not a changed semantic output/root/gas claim.',
        'Exact header reconstruction uses frame counts/widths and the saved header-inferred Boolean/native view partition, consistent across all cases. No compiled key shape was reconstructed or loaded.',
        'Program identity is cross-checked across retained report/manifest/provenance. Its graph/key digest was not recomputed because fresh key setup was prohibited.',
        'Typed claim files are distinct from saved witnesses and match them. This audit does not independently rebuild MPT roots or execute EVM semantics.',
        'Historical no_proofs_generated in frozen-provenance and proof_runs0 in build-manifest describe pre-measurement preparation; the measured report contains37 later runs.',
        'Wall-clock phase spans nest, and max RSS is cumulative process high-water. Hash/JSON audit does not establish causal timing attribution.',
    ])
write_json('audit.json', audit)
print(json.dumps({k: v for k, v in audit.items() if k not in ['inputs', 'cases_detail', 'caveats']}, indent=2))
