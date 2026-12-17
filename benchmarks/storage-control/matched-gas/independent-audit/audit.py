"""Matched-gas read-only audit. No setup, proof or verification invocation."""
from pathlib import Path
from collections import Counter, defaultdict
import csv
import hashlib
import json
import math

BASE = Path('/home/codex/work/evm-message-proof-artifacts')
CONTROLS = BASE / 'storage-matched-gas-harness'
MEASURED = BASE / 'storage-matched-gas-measured'
OUT = BASE / 'storage-matched-gas-independent-audit'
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


class FrameGeometry:
    """Only a width, not witness values; used solely for header replay."""
    def __init__(self, width):
        self.width = width

    def __len__(self):
        return self.width


class RowsGeometry:
    def __init__(self, count, width):
        self.count = count
        self.frame = FrameGeometry(width)

    def __len__(self):
        return self.count

    def __getitem__(self, index):
        assert index == 0 and self.count > 0
        return self.frame

    def __iter__(self):
        from itertools import repeat
        return repeat(self.frame, self.count)


OUT.mkdir(exist_ok=True)
manifest = load(CONTROLS / 'cases.json')
build = load(CONTROLS / 'build-manifest.json')
report = load(MEASURED / 'report.json')
runs = load(MEASURED / 'runs.json')
validation = load(MEASURED / 'validation.json')
preflight_path = BASE / 'storage-matched-gas-validation/validation.json'
preflight = load(preflight_path)
old_frozen_path = BASE / 'storage-access-controls/frozen-provenance.json'
old_frozen = load(old_frozen_path)
assert report['runs'] == runs and report['validation'] == validation
assert report['manifest'] == manifest
assert report['program_id'] == manifest['program_id'] == old_frozen['program_id']
assert manifest['source_components'] == old_frozen['source_components'] == 985
assert report['profile'] == dict(boolean='Ordinary', chunk_bits=8, x_max=24, y_max=24, z_max=16)
assert report['protocol_version'] == 14 and report['log_inv_rate'] == 1
assert len(runs) == 16 and len(validation) == len(preflight) == len(manifest['cases']) == 5
assert all(r['accepted'] is True and r['changed_statement_rejected'] is True for r in runs)
assert build['source_commit'] == 'e86e4cf173207cf165eb6d4d465f48829bcce10d'
assert build['tracked_changes'] == ''

old_frozen_rows = []
for expected in old_frozen['frozen_files']:
    actual = file_record(expected['path'])
    assert actual == expected, (actual, expected)
    old_frozen_rows.append(dict(**actual, matches_frozen=True))
assert len(old_frozen_rows) == 69
build_rows = []
for expected in [build['executable']] + list(build['libraries'].values()) + build['harness_sources']:
    actual = file_record(expected['path'])
    assert actual == expected
    build_rows.append(dict(**actual, matches_build_manifest=True))
old_build = load(BASE / 'storage-control-harness/build-manifest.json')
library_hash_comparison = {
    k: old_build['libraries'][k]['sha256'] == v['sha256']
    for k, v in build['libraries'].items()
}
import subprocess
changed_source = subprocess.check_output([
    'git', 'diff', '--name-only', old_build['source_commit'], build['source_commit'],
], cwd='/home/codex/work/lean-agents/storage-matched-gas-harness', text=True).splitlines()
assert changed_source == ['benchmarks/storage-control/README.md',
                          'benchmarks/storage-control/storage_control.rs']

labels = [c['label'] for c in manifest['cases']]
assert labels == ['original_x512', 'storage_32_sload_x448', 'storage_32_sstore_x188',
                  'storage_4096_sload_x448', 'storage_4096_sstore_x188']
schedule = [('warmup', labels[0])]
schedule += [(f'round{r + 1}', labels[(at + r) % 5]) for r in range(3) for at in range(5)]
assert [(r['round'], r['label']) for r in runs] == schedule

case_rows, input_rows, proof_rows = [], [], []
partitions_all, proofs_by_case = {}, defaultdict(list)
for case, checked, before in zip(manifest['cases'], validation, preflight):
    label, copies = case['label'], case['copies']
    assert checked['label'] == before['label'] == label
    assert checked['copies'] == before['copies'] == copies
    claim = load(case['claim'])
    witness = load(case['witness'])
    assert claim == witness['claim'] and len(witness['frames']) == 985
    statement, base_frames, initial, final = statement_and_frames(claim, witness['frames'])
    assert checked['validation'] == before['validation']
    assert checked['metadata'] == case['metadata']
    assert checked['validation']['initial_boundary'] == initial
    assert checked['validation']['final_boundary'] == final
    assert sum(map(len, witness['frames'])) == checked['validation']['total_visits']
    assert sum(sum(map(len, v)) for v in witness['frames']) == checked['validation']['witness_words']
    gas = claim['admission']['gas'] - claim['expected']['summary']['unused_gas']
    assert gas == checked['execution_gas'] == before['execution_gas']
    assert gas * copies == checked['summed_execution_gas'] == before['summed_execution_gas']
    assert checked['unused_gas'] == claim['expected']['summary']['unused_gas']
    assert checked['admitted_gas'] == claim['admission']['gas']
    for output, base in [('total_source_visits', 'total_visits'),
                         ('total_boolean_rows', 'boolean_rows'),
                         ('total_boolean_terms', 'boolean_terms'),
                         ('total_keccak_permutations', 'keccak_permutations'),
                         ('total_source_port_words', 'port_words')]:
        assert checked[output] == checked['validation'][base] * copies
    assert all(checked['repetition_validation'].values())
    assert checked['repetition_validation'] == before['repetition_validation']
    R = len(statement['read_once'])
    assert R == (35 if label == 'original_x512' else 31)
    original_counts = statement['counts']
    statement['counts'] = [1 if c == 985 else count * copies
                           for c, count in enumerate(original_counts)]
    statement['read_once'] = statement['read_once'] * copies
    saved = load(MEASURED / f'{label}-statement.json')
    assert statement == saved
    assert len(statement['counts']) == checked['all_components'] == 998
    assert len(statement['read_once']) == checked['public_rows'] == R * copies
    assert statement['counts'][985] == 1
    # Public addresses are implicit row ordinals. Their canonical adapter mapping
    # is verified algebraically without generating or accepting repeated frames.
    base_addresses = []
    for c, rows in enumerate(base_frames[986:], start=986):
        base_addresses.extend(row[0] for row in rows)
        assert len(rows) * copies == statement['counts'][c]
        for row in rows:
            assert 0 <= row[0] < R
    assert sorted(base_addresses) == list(range(R))
    assert R * copies - 1 <= MASK
    geometry = []
    for c, rows in enumerate(base_frames):
        width = len(rows[0]) if rows else 0
        assert all(len(row) == width for row in rows)
        geometry.append(RowsGeometry(statement['counts'][c], width))
    header = load(MEASURED / f'{label}-header.json')
    packed, partitions, native_ids = reconstruct_header(header, geometry)
    for c, partition in partitions.items():
        assert c not in partitions_all or partitions_all[c] == partition
        partitions_all[c] = partition
    assert native_ids == [977]
    F = statement['counts'][977]
    assert F == checked['total_keccak_permutations']
    logical_words = sum(len(rows) * len(base_frames[c][0]) if rows else 0
                        for c, rows in enumerate(geometry))
    assert packed == checked['packed_words'] == logical_words + 25 * F
    row = dict(label=label, copies=copies, execution_gas_per_copy=gas,
               summed_execution_gas=gas * copies,
               gas_difference_percent=100 * (gas * copies - 7551488) / 7551488,
               source_visits_per_copy=checked['validation']['total_visits'],
               source_visits_total=checked['total_source_visits'],
               boolean_rows_total=checked['total_boolean_rows'],
               boolean_terms_total=checked['total_boolean_terms'],
               source_port_words_total=checked['total_source_port_words'],
               public_rows_per_copy=R, public_rows_total=R * copies,
               public_address_min=0, public_address_max=R * copies - 1,
               adapter_visits_total=sum(statement['counts'][985:]), entry_anchor_visits=1,
               native_keccak_total=F, packed_words=packed, tiles=len(header['tiles']),
               word_bits=header['word_bits'], instance_bits=header['instance_bits'],
               claim_sha256=file_record(case['claim'])['sha256'],
               statement_sha256=file_record(MEASURED / f'{label}-statement.json')['sha256'],
               header_sha256=file_record(MEASURED / f'{label}-header.json')['sha256'])
    case_rows.append(row)
    input_rows.extend(file_record(case[field]) for field in ('claim', 'witness'))

by_label = {r['label']: r for r in case_rows}
for run in runs:
    label, round_ = run['label'], run['round']
    path = MEASURED / f'{round_}-{label}-proof.bin'
    record, data = file_record(path), path.read_bytes()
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
assert len(list(MEASURED.glob('*-proof.bin'))) == 16
for c in case_rows:
    samples = proofs_by_case[c['label']]
    assert len(samples) == (4 if c['label'] == labels[0] else 3)
    assert all(v == samples[0] for v in samples[1:])
    c['proof_bytes'] = len(samples[0])
    c['proof_sha256'] = hashlib.sha256(samples[0]).hexdigest()
    c['same_bytes_measured_rounds'] = True
assert len({c['proof_sha256'] for c in case_rows}) == 5

write_csv('cases.csv', case_rows)
write_csv('proof-files.csv', proof_rows)
write_csv('old-frozen-files.csv', old_frozen_rows)
write_csv('build-files.csv', build_rows)
write_csv('case-inputs.csv', input_rows)
inputs = [file_record(p) for p in [CONTROLS / 'cases.json', CONTROLS / 'build-manifest.json',
                                  MEASURED / 'report.json', MEASURED / 'runs.json',
                                  MEASURED / 'validation.json', preflight_path, old_frozen_path]]
audit = dict(
    result='PASS', scope='Read-only artifact/hash/JSON and arithmetic audit; no setup, builds, execution, proof or verifier invocation.',
    frozen_frontend_commit=build['source_commit'], original_backend_source_commit=old_build['source_commit'],
    program_id=report['program_id'], profile=report['profile'], protocol_version=14,
    source_components=985, complete_components=998, cases=5, measured_samples_per_case=3,
    warmup_samples=1, audited_runs=16, accepted_flags=16, changed_statement_rejected_flags=16,
    exact_within_case_proof_bytes=True, warmup_equals_original_measured_proof=True,
    unique_proof_hashes=5, old_frozen_files_matching=69, new_build_files_matching=9,
    linked_library_hashes_same_as_original_build=library_hash_comparison,
    source_changes_since_original_build=changed_source,
    base_claim_boundaries_reconstructed=5, repeated_statements_reconstructed_from_claims_and_counts=5,
    count_multipliers_and_single_anchor_checked=5, public_row_address_bijections_checked=5,
    conditional_header_replays=5, packed_words_reconciled_with_native_midpoints=5,
    cases_detail=case_rows, inputs=inputs,
    caveats=[
        'Accepted/negative outcomes are retained harness flags, not independent cryptographic reverification here.',
        'Negative check changes first read_once row coordinate1, tag89 to88; it is not a changed semantic output/root claim.',
        'Repeated frames are not serialized. Exact source cloning and address shifts are source-reviewed invariants and saved checker outcomes, not independently decoded hidden proof values.',
        'Header replay uses base frame widths/repeated counts and retained-header-inferred Boolean/native view partitions, consistent across cases. No compiled key shape was regenerated.',
        'Program identity is cross-checked across retained records, not recomputed through key setup.',
        'The new build is frozen across all five cases. Its rcs and serde_json rlib bytes differ from the earlier study build; tracing/parallel/verifier hashes match. Git changes are confined to the benchmark frontend and its README, so no byte-identical old/new backend-build claim is made.',
        'execution_gas is per copy; summed_execution_gas multiplies copies. Repeated run/state/allocator origins mean closed workloads, not a transaction batch/block or one larger EVM message.',
        'Logical MPT roots/EVM semantics are not independently recomputed by this artifact audit.',
        'Build manifest proof_runs0 is historical preparation metadata. Phase spans nest and RSS is process high-water.',
    ])
write_json('audit.json', audit)
print(json.dumps({k: v for k, v in audit.items() if k not in ['inputs', 'cases_detail', 'caveats']}, indent=2))
