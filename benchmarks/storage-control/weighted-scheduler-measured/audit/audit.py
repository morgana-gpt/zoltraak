"""Read-only retained-artifact audit. No key, prover or verifier invocation."""
import ast
import csv
import hashlib
import json
from pathlib import Path
import statistics

BASE = Path('/home/codex/work/evm-message-proof-artifacts')
PAIR = BASE / 'weighted-row-scheduler-paired'
OUT = Path(__file__).resolve().parent


def load(path):
    return json.loads(Path(path).read_text())


def record(path):
    path = Path(path)
    with path.open('rb') as f:
        sha = hashlib.file_digest(f, 'sha256').hexdigest()
    return {'path': str(path), 'bytes': path.stat().st_size, 'sha256': sha}


def write_json(name, data):
    (OUT / name).write_text(json.dumps(data, indent=2) + '\n')


def write_csv(name, data):
    with (OUT / name).open('w') as f:
        writer = csv.DictWriter(f, fieldnames=list(data[0]), lineterminator='\n')
        writer.writeheader()
        writer.writerows(data)


reports = {arm: load(PAIR / arm / 'report.json') for arm in ['baseline', 'candidate']}
root = load(PAIR / 'root-manifest.json')
parity = load(PAIR / 'root-parity.json')
for key in ['manifest', 'profile', 'program_id', 'protocol_version', 'log_inv_rate', 'scope', 'timing_scope']:
    assert reports['baseline'][key] == reports['candidate'][key], key
for arm, report in reports.items():
    assert report['runs'] == load(PAIR / arm / 'runs.json')
    assert report['validation'] == load(PAIR / arm / 'validation.json')
assert len(reports['baseline']['runs']) == len(reports['candidate']['runs']) == 16
assert reports['baseline']['manifest'] == load(BASE / 'storage-matched-gas-harness/cases.json')
assert record(root['candidate_manifest'])['sha256'] == root['candidate_manifest_sha256']
assert load(root['candidate_manifest']) == root['candidate']

builds = {
    'baseline': load(BASE / 'storage-matched-gas-harness/build-manifest.json'),
    'candidate': root['candidate'],
}
assert builds['baseline']['executable']['sha256'] == root['baseline_gas']
assert builds['candidate']['source_commit'] == '07ccb449c2b67c5894cd87c797675828b1be97ee'
assert builds['candidate']['tracked_changes'] == ''
build_records = []
for arm, build in builds.items():
    for item in [build['executable'], *build['libraries'].values(), *build['harness_sources']]:
        actual = record(item['path'])
        assert actual['sha256'] == item['sha256'] and actual['bytes'] == item['bytes']
        build_records.append({'arm': arm, **actual})
for name in ['serde_json', 'tracing', 'parallel', 'leanvm_verifier']:
    assert builds['baseline']['libraries'][name]['sha256'] == builds['candidate']['libraries'][name]['sha256']
assert [x['sha256'] for x in builds['baseline']['harness_sources']] == [x['sha256'] for x in builds['candidate']['harness_sources']]
assert builds['baseline']['native_flags'] == builds['candidate']['native_flags'] == '-C target-cpu=native'

proofs = []
for arm, report in reports.items():
    expected = set()
    for run in report['runs']:
        assert run['accepted'] and run['changed_statement_rejected']
        path = PAIR / arm / f"{run['round']}-{run['label']}-proof.bin"
        item = record(path)
        assert item['bytes'] == run['proof_bytes']
        proofs.append({'arm': arm, 'round': run['round'], 'label': run['label'], **item})
        expected.add(path.name)
    assert expected == {path.name for path in (PAIR / arm).glob('*-proof.bin')}
proof_map = {(r['arm'], r['round'], r['label']): r for r in proofs}
for run in reports['baseline']['runs']:
    a, b = [proof_map[(arm, run['round'], run['label'])] for arm in ['baseline', 'candidate']]
    assert (a['bytes'], a['sha256']) == (b['bytes'], b['sha256'])
assert parity['all_32_accepted_and_changed_coordinate_rejected']
assert {p['file']: p['sha256'] for p in parity['paired_identical_proofs']} == {
    Path(p['path']).name: p['sha256'] for p in proofs if p['arm'] == 'baseline'}

# Reuse only the four literal packet/statement reconstruction functions and
# schema constants from the already-published independent matched-gas audit.
# Its top-level artifact audit and header replay are not executed here.
recipe = BASE / 'storage-matched-gas-independent-audit/audit.py'
tree = ast.parse(recipe.read_text())
functions = {'word', 'limbs', 'boundaries', 'statement_and_frames'}
nodes = [node for node in tree.body if
    isinstance(node, ast.FunctionDef) and node.name in functions or
    isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == 'SCHEMAS' for t in node.targets)]
namespace = {'MASK': (1 << 64) - 1, 'M': 52, 'MARKER': 0x45564D4D53475031}
exec(compile(ast.Module(body=nodes, type_ignores=[]), str(recipe), 'exec'), namespace)
catalogue = load(BASE / 'storage-matched-gas-analysis/catalogue.json')['components']
assert len(catalogue) == 998

cases, claims, endpoints = [], [], []
for index, spec in enumerate(reports['baseline']['manifest']['cases']):
    label, copies = spec['label'], spec['copies']
    claim, witness = load(spec['claim']), load(spec['witness'])
    assert claim == witness['claim']
    frames = witness['frames']
    assert len(frames) == 985
    statement, _, initial, final = namespace['statement_and_frames'](claim, frames)
    statement['counts'] = [count if i == 985 else count * copies for i, count in enumerate(statement['counts'])]
    statement['read_once'] *= copies
    gas = claim['admission']['gas'] - claim['expected']['summary']['unused_gas']
    for arm in ['baseline', 'candidate']:
        actual_statement = load(PAIR / arm / f'{label}-statement.json')
        assert statement == actual_statement, (label, arm, 'statement')
        validation = reports[arm]['validation'][index]
        assert validation['label'] == label and validation['copies'] == copies
        assert gas == validation['execution_gas']
        assert gas * copies == validation['summed_execution_gas']
        assert validation['validation']['initial_boundary'] == initial
        assert validation['validation']['final_boundary'] == final
        source_counts = [len(rows) for rows in frames]
        assert sum(source_counts) * copies == validation['total_source_visits']
        for output, field in [('total_boolean_rows', 'boolean_rows'), ('total_boolean_terms', 'boolean_terms')]:
            assert sum(catalogue[i][field] * n * copies for i, n in enumerate(source_counts)) == validation[output]
        assert sum((catalogue[i]['send_port_words'] + catalogue[i]['receive_port_words']) * n * copies
                   for i, n in enumerate(source_counts)) == validation['total_source_port_words']
        assert sum(n * copies for i, n in enumerate(source_counts) if catalogue[i]['kind'] == 'keccak') == validation['total_keccak_permutations']
        visits = {catalogue[i]['name']: n for i, n in enumerate(source_counts) if n}
        assert visits == validation['validation']['component_visits']
    header_before, header_after = [load(PAIR / arm / f'{label}-header.json') for arm in ['baseline', 'candidate']]
    assert header_before == header_after
    assert header_before['instance_bits'] == max(statement['counts']).bit_length() - (max(statement['counts']) & (max(statement['counts']) - 1) == 0)
    for suffix in ['statement', 'header']:
        for arm in ['baseline', 'candidate']:
            endpoints.append({'arm': arm, 'label': label, 'kind': suffix,
                              **record(PAIR / arm / f'{label}-{suffix}.json')})
    claims.extend([record(spec['claim']), record(spec['witness'])])
    measured = {arm: [run for run in reports[arm]['runs'] if run['label'] == label and run['round'] != 'warmup']
                for arm in ['baseline', 'candidate']}
    assert all(len(runs) == 3 for runs in measured.values())
    hashes = {r['sha256'] for r in proofs if r['label'] == label}
    assert len(hashes) == 1
    row = {'label': label, 'copies': copies, 'execution_gas_per_copy': gas,
        'summed_execution_gas': gas * copies,
        'source_visits': reports['baseline']['validation'][index]['total_source_visits'],
        'boolean_rows': reports['baseline']['validation'][index]['total_boolean_rows'],
        'native_keccak': reports['baseline']['validation'][index]['total_keccak_permutations'],
        'proof_bytes': next(p['bytes'] for p in proofs if p['label'] == label),
        'proof_sha256': hashes.pop(), 'paired_header_equal': True, 'independent_statement_match': True}
    for arm, runs in measured.items():
        times = [run['prove_ms'] for run in runs]
        row.update({f'{arm}_prove_median_ms': statistics.median(times),
                    f'{arm}_prove_min_ms': min(times), f'{arm}_prove_max_ms': max(times)})
    row['median_time_reduction_percent'] = 100 * (1 - row['candidate_prove_median_ms'] / row['baseline_prove_median_ms'])
    cases.append(row)

phases = []
for case in cases:
    label = case['label']
    for arm in ['baseline', 'candidate']:
        runs = [run for run in reports[arm]['runs'] if run['label'] == label and run['round'] != 'warmup']
        names = sorted(set.intersection(*(set(run['phase_profile']) for run in runs)))
        for name in names:
            samples = [run['phase_profile'][name][1] for run in runs]
            phases.append({'case': label, 'arm': arm, 'phase': name,
                'sample1_ms': samples[0], 'sample2_ms': samples[1], 'sample3_ms': samples[2],
                'median_ms': statistics.median(samples), 'min_ms': min(samples), 'max_ms': max(samples)})

write_csv('proof-files.csv', proofs)
write_csv('cases.csv', cases)
write_csv('phase-samples.csv', phases)
write_csv('build-files.csv', build_records)
write_csv('endpoints.csv', endpoints)
inputs = [record(PAIR / name) for name in ['root-manifest.json', 'root-parity.json']]
inputs += [record(PAIR / arm / name) for arm in ['baseline', 'candidate'] for name in ['report.json', 'runs.json', 'validation.json']]
inputs += [record(recipe), record(BASE / 'storage-matched-gas-analysis/catalogue.json')]
write_json('audit.json', {'scope': 'Retained artifact audit; no key setup, prover or verifier invoked.',
    'all_32_retained_acceptance_and_negative_flags_true': True,
    'all_32_file_sizes_match': True, 'all_16_pairs_byte_identical': True,
    'same_three_proofs_per_case_and_warmup': True, 'five_independently_reconstructed_statements': True,
    'same_headers_and_fixed_program_profile': True, 'same_actual_counts_rows_terms_ports_keccak': True,
    'all_recorded_build_files_unchanged': True,
    'negative_scope': 'The timed harness flips read_once[0][1], packet tag 89 to 88; no independent semantic root/output mutation.',
    'limitations': ['Acceptance is the retained harness result, not fresh cryptographic verification by this audit.',
        'Header equality is checked across arms; no compiled-key or inferred-view header replay is performed.',
        'Worker schedules, cache behavior and measured per-phase causality are not reconstructed.'],
    'inputs': inputs, 'cases': cases, 'claim_witness_inputs': claims})
print(json.dumps(cases, indent=2))
