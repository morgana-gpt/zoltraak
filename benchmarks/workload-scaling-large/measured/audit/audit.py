"""Read-only audit of the retained larger-scaling panel; no cryptographic execution."""
import csv
import hashlib
import json
from pathlib import Path
import statistics

import claim_recipe as recipe

BASE = Path('/home/codex/work/evm-message-proof-artifacts')
PANEL = BASE / 'final-large-scaling'
OUT = Path(__file__).resolve().parent
REPO = OUT.parents[3]
PRIOR = BASE / 'final-integrated-prover/original-candidate'


def load(path):
    return json.loads(Path(path).read_text())


def record(path):
    path = Path(path)
    with path.open('rb') as file:
        digest = hashlib.file_digest(file, 'sha256').hexdigest()
    return dict(path=str(path), bytes=path.stat().st_size, sha256=digest)


def save_json(name, value):
    (OUT / name).write_text(json.dumps(value, indent=2) + '\n')


def save_csv(name, rows):
    with (OUT / name).open('w', newline='') as file:
        writer = csv.DictWriter(file, fieldnames=list(rows[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


root = load(PANEL / 'root-manifest.json')
report = load(PANEL / 'proofs/report.json')
runs = load(PANEL / 'proofs/runs.json')
assert report == load(PANEL / 'stdout.json')
assert report['runs'] == runs
assert report['validation'] == load(PANEL / 'proofs/validation.json')
lines = [json.loads(line) for line in (PANEL / 'stderr.jsonl').read_text().splitlines()]
assert [line['result'] for line in lines if line['stage'] == 'proved'] == runs
assert [line['workload'] for line in lines if line['stage'] == 'validated'] == report['validation']
assert len(runs) == 13 and all(r['accepted'] is True and r['changed_statement_rejected'] is True for r in runs)
assert report['multipliers'] == root['copies'] == [512, 1024, 1536, 2048]
assert report['measured_rounds'] == root['rounds'] == 3
assert root['warmup_copies'] == 1
assert report['matrix_mode'] == 'parallel'
assert report['backend_threads'] == 24 and report['rayon_num_threads_env'] == '48'
assert root['env'] == dict(RAYON_NUM_THREADS='48', RCS_BOOLEAN_MATRIX_EVALUATION='parallel')
assert root['limit']['RLIMIT_AS_bytes'] == 24 * 2**30
assert root['limit']['MemAvailable_kib_before'] >= root['limit']['minimum_MemAvailable_kib'] == 32 * 2**20
assert report['source_components'] == 985 and report['all_components'] == 998
assert report['source_width'] == 52 and report['tuple_words'] == 56
assert report['input_bits'] == 14 and report['output_bits'] == 13
assert report['protocol_version'] == 14 and report['log_inv_rate'] == 1
assert report['profile'] == dict(boolean='Ordinary', chunk_bits=8, x_max=24, y_max=24, z_max=16)
assert root['runtime_commit'] == '1bb30176777c0132a928adb5bb238407be60c51b'
assert root['driver_commit'] == '3859db5cbc99547bf17c48fd2698c93284e207cb'

build = root['build_manifest']
build_path = BASE / 'workload-scaling-final-large/build-manifest.json'
assert load(build_path) == build
assert record(build_path)['sha256'] == root['build_manifest_sha256']
assert load(REPO / 'benchmarks/workload-scaling-large/build-manifest.json') == build
assert build['runtime_commit'] == root['runtime_commit']
parent = load(build['parent_manifest']['path'])
assert parent == load(REPO / 'benchmarks/workload-scaling-large/parent-runtime-manifest.json')
assert parent['source_commit'] == build['runtime_commit']
assert parent['runtime_fingerprint'] == build['runtime_fingerprint']
expected_files = [build['parent_manifest'], build['adapted_base_driver'],
                  *build['libraries'], *build['files'], *build['tracked_sources'], *parent['files']]
build_files, seen = [], set()
for expected in expected_files:
    actual = record(expected['path'])
    assert actual == expected, (actual, expected)
    if actual['path'] not in seen:
        seen.add(actual['path'])
        build_files.append(dict(**actual, matches_frozen=True))
caller = Path(build['files'][1]['path']).read_text()
base_caller = Path(build['adapted_base_driver']['path']).read_text()
assert caller == base_caller.replace('1..=512', '1..=2048').replace('1 through 512', '1 through 2048')
assert base_caller == caller.replace('1..=2048', '1..=512').replace('1 through 2048', '1 through 512')

proofs, endpoints = [], []
for run in runs:
    path = PANEL / 'proofs' / f"{run['round']}-{run['copies']}x-proof.bin"
    item = record(path)
    assert item['bytes'] == run['proof_bytes']
    proofs.append(dict(copies=run['copies'], round=run['round'], **item))
assert {Path(p['path']).name for p in proofs} == {p.name for p in (PANEL / 'proofs').glob('*-proof.bin')}
assert [(r['round'], r['copies']) for r in runs] == [('warmup', 1)] + [
    (f'round{round + 1}', root['copies'][(at + round) % 4])
    for round in range(3) for at in range(4)]

spec = load(BASE / 'storage-matched-gas-harness/cases.json')['cases'][0]
claim, witness = load(spec['claim']), load(spec['witness'])
assert claim == witness['claim'] and len(witness['frames']) == 985
base, frames, initial, final = recipe.statement_and_frames(claim, witness['frames'])
assert len(base['read_once']) == 35 and sum(base['counts'][:985]) == 445
base_words = sum(len(frame) for instances in frames for frame in instances)
gas_per_copy = claim['admission']['gas'] - claim['expected']['summary']['unused_gas']
assert gas_per_copy == 14749
assert base == load(PRIOR / '1x-statement.json')
catalogue_path = BASE / 'storage-matched-gas-analysis/catalogue.json'
catalogue = load(catalogue_path)['components']
assert len(catalogue) == len(base['counts']) == 998
prior = load(PRIOR / 'report.json')
for key in ['program_id', 'profile', 'protocol_version', 'log_inv_rate', 'matrix_mode', 'matrix_plan']:
    assert report[key] == prior[key]
assert report['program_id'] == load(BASE / 'storage-matched-gas-harness/cases.json')['program_id']

cases, phases, samples, partitions = [], [], [], []
for index, copies in enumerate(root['copies']):
    expected = dict(base)
    expected['counts'] = [count if component == 985 else count * copies
                          for component, count in enumerate(base['counts'])]
    expected['read_once'] = base['read_once'] * copies
    statement_path = PANEL / 'proofs' / f'{copies}x-statement.json'
    assert load(statement_path) == expected
    source_counts = expected['counts'][:985]
    rows = sum(c['boolean_rows'] * n for c, n in zip(catalogue, expected['counts']))
    terms = sum(c['boolean_terms'] * n for c, n in zip(catalogue, expected['counts']))
    ports = sum((c['send_port_words'] + c['receive_port_words']) * n
                for c, n in zip(catalogue, expected['counts']))
    keccak = sum(n for c, n in zip(catalogue, expected['counts']) if c['kind'] == 'keccak')
    frame_words = (base_words - 1) * copies + 1
    v = report['validation'][index]
    assert v['copies'] == copies
    assert v['boolean_rows'] == rows and v['boolean_terms'] == terms
    assert v['port_words'] == ports and v['frame_words'] == frame_words
    assert v['source_visits'] == sum(source_counts) == 445 * copies
    assert v['total_visits'] == sum(expected['counts']) == 480 * copies + 1
    assert v['adapter_visits'] == 35 * copies + 1 and v['anchor_visits'] == 1
    assert v['public_rows'] == len(expected['read_once']) == 35 * copies
    assert v['keccak_permutations'] == keccak == 17 * copies
    assert v['native_keccak_blocks'] == (keccak + 255) // 256
    assert all(v[k] is True for k in ['local_equations', 'full_integer_multiset_balance',
                                    'changed_public_row_rejected', 'duplicate_public_addresses_rejected'])
    assert v['local_equation_validation'] == 'base_actual_equations_plus_exact_clone_invariant_and_zero_equation_adapters'
    header_path = PANEL / 'proofs' / f'{copies}x-header.json'
    header = load(header_path)
    geometry = [recipe.RowsGeometry(n, len(frames[i][0]) if frames[i] else 0)
                for i, n in enumerate(expected['counts'])]
    packed, partition, native_ids = recipe.reconstruct_header(header, geometry)
    partitions.append(partition)
    assert len(native_ids) == 1 and expected['counts'][native_ids[0]] == keccak
    assert packed == frame_words + 25 * keccak == 15653 * copies + 1
    assert header['instance_bits'] == (max(expected['counts']) - 1).bit_length()
    assert max(expected['counts']) == 64 * copies
    if copies == 512:
        for kind in ['statement', 'header']:
            current = record(PANEL / 'proofs' / f'{copies}x-{kind}.json')
            previous = record(PRIOR / f'{copies}x-{kind}.json')
            assert current['sha256'] == previous['sha256'] and current['bytes'] == previous['bytes']
    for path in [statement_path, header_path]:
        endpoints.append(dict(copies=copies, kind=path.stem.split('-')[-1], **record(path)))
    selected = [r for r in runs if r['copies'] == copies]
    assert len(selected) == 3 and {r['round'] for r in selected} == {'round1', 'round2', 'round3'}
    actual_proofs = [p for p in proofs if p['copies'] == copies]
    assert len({p['sha256'] for p in actual_proofs}) == 1
    proof_hash = actual_proofs[0]['sha256']
    for run in selected:
        lane = 1 << (header['word_bits'] - 6)
        written = (packed + lane - 1) // lane * lane
        assert run['packed_words'] == packed and run['tiles'] == len(header['tiles'])
        assert run['pcs'] == dict(header_word_bits=header['word_bits'], header_domain_words=1 << header['word_bits'],
                                  initial_folding_factor=6, lane_words=lane, pcs_domain_words=1 << header['word_bits'],
                                  pcs_stack_log=header['word_bits'], written_lanes=written // lane, written_words=written)
        samples.append({k: run[k] for k in ['copies', 'round', 'prove_ms', 'verify_ms', 'pack_ms', 'proof_bytes',
                                           'max_rss_kib']} | run['rusage'])
    times = [r['prove_ms'] for r in selected]
    row = dict(copies=copies, summed_gas=gas_per_copy * copies, prove_median_ms=statistics.median(times),
               prove_min_ms=min(times), prove_max_ms=max(times), proof_bytes=actual_proofs[0]['bytes'],
               proof_sha256=proof_hash, instance_bits=header['instance_bits'], word_bits=header['word_bits'],
               packed_words=packed, tiles=len(header['tiles']), keccak_permutations=keccak,
               keccak_blocks_256=v['native_keccak_blocks'], boolean_rows=rows, boolean_terms=terms,
               port_words=ports, source_visits=445 * copies, total_visits=sum(expected['counts']))
    for phase in sorted(set.intersection(*(set(r['phase_profile']) for r in selected))):
        values = [r['phase_profile'][phase][1] for r in selected]
        phases.append(dict(copies=copies, phase=phase, sample1_ms=values[0], sample2_ms=values[1],
                           sample3_ms=values[2], median_ms=statistics.median(values), min_ms=min(values), max_ms=max(values)))
    cases.append(row)
assert all(p == partitions[0] for p in partitions)
for row in cases:
    row['ratio_to_512_median'] = row['prove_median_ms'] / cases[0]['prove_median_ms']

parity = []
for copies, rounds in [(1, ['warmup']), (512, ['round1', 'round2', 'round3'])]:
    current = next(p for p in proofs if p['copies'] == copies)
    for round in rounds:
        path = PRIOR / f'{round}-{copies}x-proof.bin'
        prior_proof = record(path)
        assert prior_proof['sha256'] == current['sha256'] and prior_proof['bytes'] == current['bytes']
        parity.append(dict(copies=copies, **prior_proof, equals_current_sha256=current['sha256']))

save_csv('build-files.csv', build_files)
save_csv('proof-files.csv', proofs)
save_csv('endpoints.csv', endpoints)
save_csv('cases.csv', cases)
save_csv('phase-samples.csv', phases)
save_csv('run-samples.csv', samples)
save_csv('prior-proof-parity.csv', parity)
save_json('audit.json', dict(scope='Saved-artifact audit only; no source compiler, key setup, packer, executor, prover or verifier invoked.',
    all_13_retained_acceptance_and_negative_flags_true=True, all_13_proof_sizes_match=True,
    three_byte_identical_measured_proofs_per_size=True, all_four_typed_statements_reconstructed=True,
    four_conditional_header_replays=True, partitions_agree_across_sizes=True,
    all_counts_rows_terms_ports_frames_keccak_pcs_match=True, prior_final_1bb_512_proofs_and_endpoints_equal=True,
    prior_final_1bb_warmup_proof_equal=True, all_recorded_build_files_unchanged=True,
    frozen_build_file_count=len(build_files), exact_caller_cap_only_diff=True,
    negative_scope='Only first public packet tag 89 to 88; not an independently mutated semantic root/output.',
    memory_scope='Peak cumulative whole-process RSS with all four workloads prepacked; not per-case RSS or an address-space measurement.',
    peak_rss_kib=max(r['max_rss_kib'] for r in runs),
    limitations=['Retained acceptance is harness evidence; this audit does not re-verify cryptographically.',
                 'Header replay is conditional on saved-header-inferred local Boolean/native view partitions; no compiled key is regenerated.',
                 'Repeated raw frames are not saved. Exact clone/address invariants and full integer-balance checks are source-reviewed checker evidence.',
                 'Only three measured samples per size, one workload family, one host/build and one fixed key; no global asymptotic or transaction-throughput claim.',
                 'The legacy baseline_commit=1ac228 label is historical; manifests identify actual runtime 1bb3017.'],
    inputs=[record(PANEL / p) for p in ['root-manifest.json', 'stdout.json', 'stderr.jsonl',
        'proofs/report.json', 'proofs/runs.json', 'proofs/validation.json']] + [record(spec[k]) for k in ['witness', 'claim']]
        + [record(catalogue_path), record(BASE / 'storage-matched-gas-independent-audit/audit.py'), record(PRIOR / 'report.json')],
    cases=cases))
print(json.dumps(dict(audit_pass=True, retained_proofs=13, conditional_headers=4, typed_statements=4,
                      frozen_build_files=len(build_files), cases=cases), indent=2))
