"""Audit retained incremental panels. Never invokes setup/prove/verify."""
import ast
import csv
import hashlib
import json
from pathlib import Path
import statistics
import subprocess

BASE = Path('/home/codex/work/evm-message-proof-artifacts')
PAIR = BASE / 'weighted-domain-cutoff-incremental'
OUT = Path(__file__).resolve().parent


def load(path):
    return json.loads(Path(path).read_text())


def record(path):
    path = Path(path)
    with path.open('rb') as f:
        digest = hashlib.file_digest(f, 'sha256').hexdigest()
    return {'path': str(path), 'bytes': path.stat().st_size, 'sha256': digest}


def save_json(name, data):
    (OUT / name).write_text(json.dumps(data, indent=2) + '\n')


def save_csv(name, data):
    with (OUT / name).open('w') as f:
        w = csv.DictWriter(f, fieldnames=list(data[0]), lineterminator='\n')
        w.writeheader()
        w.writerows(data)


root = load(PAIR / 'root-manifest.json')
build_files = []
for arm in ['baseline', 'candidate']:
    path = ('/home/codex/work/lean/.local/integrated-boolean-fixed-xor/manifest.json' if arm == 'baseline'
            else str(BASE / 'weighted-domain-cutoff/build-manifest.json'))
    assert record(path)['sha256'] == root[arm + '_manifest_sha256']
    assert load(path) == root[arm]
    build = root[arm]
    items = build['files'] if arm == 'baseline' else [*build['libraries'].values(),
        *build['executables'].values(), *build['harness_sources'], *build['source_files'], build['tool_lock']]
    for item in items:
        checkout = Path('/home/codex/work/lean' if arm == 'baseline' else '/home/codex/work/lean-agents/weighted-domain-cutoff')
        try:
            relative = str(Path(item['path']).relative_to(checkout))
        except ValueError:
            relative = ''
        if relative.startswith('src/') or relative == 'tools/evm-message-proof/Cargo.lock':
            # Tracked source paths may move after root integrates the candidate.
            # Authenticate the recorded immutable commit bytes, not the later
            # checkout; frozen executables/libraries/harness copies use disk.
            data = subprocess.check_output(['git', 'show', f"{build['source_commit']}:{relative}"], cwd='/home/codex/work/lean')
            digest = hashlib.sha256(data).hexdigest()
            assert len(data) == item['bytes'] and digest == item['sha256']
            current = Path(item['path'])
            build_files.append({'arm': arm, 'path': item['path'], 'bytes': len(data), 'sha256': digest,
                'verification': 'published_commit_blob', 'source_commit': build['source_commit'],
                'current_worktree_matches': current.exists() and record(current)['sha256'] == digest})
            continue
        actual = record(item['path'])
        assert actual['bytes'] == item['bytes'] and actual['sha256'] == item['sha256']
        build_files.append({'arm': arm, **actual, 'verification': 'frozen_disk_file',
                            'source_commit': '', 'current_worktree_matches': ''})
assert root['baseline']['source_commit'] == '0875ad40dcae83a942dd0697ea0762fed63a175c'
assert root['candidate']['source_commit'] == '72af8491aadb73ab1395bf9c7b0c84b1041508bc'
assert root['candidate']['tracked_changes'] == ''
assert all(root['candidate']['non_rcs_libraries_match_e2_and_current_main'].values())
for key in ['profile', 'target', 'features', 'declared_features', 'rustflags']:
    assert root['baseline']['runtime_fingerprint'][key] == root['candidate']['runtime_fingerprint'][key]

reports, proofs, endpoints = {}, [], []
for panel, size in [('original', 19), ('gas', 16)]:
    reports[panel] = {arm: load(PAIR / f'{panel}-{arm}/report.json') for arm in ['baseline', 'candidate']}
    for key in ['program_id', 'profile', 'protocol_version', 'log_inv_rate', 'scope']:
        assert reports[panel]['baseline'][key] == reports[panel]['candidate'][key]
    parity = load(PAIR / f'{panel}-root-parity.json')
    assert parity[f'all_{2 * size}_accepted_and_changed_coordinate_rejected']
    for arm, report in reports[panel].items():
        folder = PAIR / f'{panel}-{arm}'
        assert report['runs'] == load(folder / 'runs.json')
        assert report['validation'] == load(folder / 'validation.json')
        assert len(report['runs']) == size
        files = set()
        for run in report['runs']:
            assert run['accepted'] and run['changed_statement_rejected']
            label = run['label'] if panel == 'gas' else f"{run['copies']}x"
            path = folder / f"{run['round']}-{label}-proof.bin"
            item = record(path)
            assert item['bytes'] == run['proof_bytes']
            proofs.append({'panel': panel, 'arm': arm, 'label': label, 'round': run['round'], **item})
            files.add(path.name)
        assert files == {path.name for path in folder.glob('*-proof.bin')}
    pairs = {}
    for p in [p for p in proofs if p['panel'] == panel]:
        key = Path(p['path']).name
        if key in pairs:
            assert pairs[key]['sha256'] == p['sha256'] and pairs[key]['bytes'] == p['bytes']
        else:
            pairs[key] = p
    assert len(pairs) == size
    assert {p['file']: p['sha256'] for p in parity['paired_identical_proofs']} == {name: p['sha256'] for name, p in pairs.items()}

for report in [reports['original']['baseline'], reports['gas']['baseline']]:
    assert report['program_id'] == reports['original']['baseline']['program_id']
    assert report['profile'] == reports['original']['baseline']['profile']

# The literal claim constructor was published independently of the Rust bridge.
# Execute only these definitions, not its top-level audit or any header replay.
recipe = BASE / 'storage-matched-gas-independent-audit/audit.py'
nodes = [node for node in ast.parse(recipe.read_text()).body if
    isinstance(node, ast.FunctionDef) and node.name in {'word', 'limbs', 'boundaries', 'statement_and_frames'} or
    isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == 'SCHEMAS' for t in node.targets)]
ns = {'MASK': (1 << 64) - 1, 'M': 52, 'MARKER': 0x45564D4D53475031}
exec(compile(ast.Module(body=nodes, type_ignores=[]), str(recipe), 'exec'), ns)
catalogue = load(BASE / 'storage-matched-gas-analysis/catalogue.json')['components']
manifest = reports['gas']['baseline']['manifest']
assert manifest == reports['gas']['candidate']['manifest'] == load(BASE / 'storage-matched-gas-harness/cases.json')


def reconstruct(spec, copies):
    claim, witness = load(spec['claim']), load(spec['witness'])
    assert claim == witness['claim'] and len(witness['frames']) == 985
    statement, frames, initial, final = ns['statement_and_frames'](claim, witness['frames'])
    statement['counts'] = [count if i == 985 else count * copies for i, count in enumerate(statement['counts'])]
    statement['read_once'] *= copies
    base_words = sum(len(frame) for instances in frames for frame in instances)
    return statement, claim, initial, final, (base_words - 1) * copies + 1


cases, phases = [], []
for panel in ['original', 'gas']:
    specs = ([dict(manifest['cases'][0], copies=copies) for copies in reports[panel]['baseline']['multipliers']]
             if panel == 'original' else manifest['cases'])
    for index, spec in enumerate(specs):
        copies = spec['copies']
        label = spec['label'] if panel == 'gas' else f'{copies}x'
        statement, claim, initial, final, frame_words = reconstruct(spec, copies)
        source_counts = statement['counts'][:985]
        rows = sum(catalogue[i]['boolean_rows'] * n for i, n in enumerate(source_counts))
        terms = sum(catalogue[i]['boolean_terms'] * n for i, n in enumerate(source_counts))
        source_ports = sum((catalogue[i]['send_port_words'] + catalogue[i]['receive_port_words']) * n for i, n in enumerate(source_counts))
        all_ports = sum((c['send_port_words'] + c['receive_port_words']) * n for c, n in zip(catalogue, statement['counts']))
        keccak = sum(n for c, n in zip(catalogue, statement['counts']) if c['kind'] == 'keccak')
        gas = (claim['admission']['gas'] - claim['expected']['summary']['unused_gas']) * copies
        for arm in ['baseline', 'candidate']:
            folder = PAIR / f'{panel}-{arm}'
            assert statement == load(folder / f'{label}-statement.json')
            v = reports[panel][arm]['validation'][index]
            assert v['copies'] == copies
            if panel == 'original':
                assert v['boolean_rows'] == rows and v['boolean_terms'] == terms
                assert v['source_visits'] == sum(source_counts)
                assert v['total_visits'] == sum(statement['counts'])
                assert v['adapter_visits'] == sum(statement['counts'][985:])
                assert v['anchor_visits'] == 1
                assert v['public_rows'] == len(statement['read_once'])
                assert v['frame_words'] == frame_words
                assert v['port_words'] == all_ports and v['keccak_permutations'] == keccak
                assert v['full_integer_multiset_balance'] and v['local_equations'] and v['changed_public_row_rejected']
                assert v['duplicate_public_addresses_rejected'] == (copies > 1)
            else:
                assert v['label'] == label and v['total_boolean_rows'] == rows and v['total_boolean_terms'] == terms
                assert v['total_source_visits'] == sum(source_counts)
                assert v['total_source_port_words'] == source_ports and v['total_keccak_permutations'] == keccak
                assert v['summed_execution_gas'] == gas
                assert v['validation']['initial_boundary'] == initial and v['validation']['final_boundary'] == final
            for kind in ['statement', 'header']:
                endpoints.append({'panel': panel, 'arm': arm, 'label': label, 'kind': kind, **record(folder / f'{label}-{kind}.json')})
        headers = [load(PAIR / f'{panel}-{arm}/{label}-header.json') for arm in ['baseline', 'candidate']]
        assert headers[0] == headers[1]
        hashes = {p['sha256'] for p in proofs if p['panel'] == panel and p['label'] == label}
        assert len(hashes) == 1
        row = {'panel': panel, 'label': label, 'copies': copies, 'summed_execution_gas': gas,
            'source_visits': sum(source_counts), 'boolean_rows': rows, 'source_port_words': source_ports,
            'keccak': keccak, 'instance_bits': headers[0]['instance_bits'], 'word_bits': headers[0]['word_bits'],
            'proof_sha256': hashes.pop()}
        for arm in ['baseline', 'candidate']:
            runs = [r for r in reports[panel][arm]['runs'] if r['round'] != 'warmup' and
                (r.get('label') == label if panel == 'gas' else r['copies'] == copies)]
            assert len(runs) == 3
            times = [r['prove_ms'] for r in runs]
            row.update({f'{arm}_median_ms': statistics.median(times), f'{arm}_min_ms': min(times), f'{arm}_max_ms': max(times)})
            for phase in sorted(set.intersection(*(set(r['phase_profile']) for r in runs))):
                values = [r['phase_profile'][phase][1] for r in runs]
                phases.append({'panel': panel, 'arm': arm, 'label': label, 'phase': phase,
                    'sample1_ms': values[0], 'sample2_ms': values[1], 'sample3_ms': values[2],
                    'median_ms': statistics.median(values), 'min_ms': min(values), 'max_ms': max(values)})
        row['median_change_percent'] = 100 * (row['candidate_median_ms'] / row['baseline_median_ms'] - 1)
        cases.append(row)

save_csv('cases.csv', cases)
save_csv('phase-samples.csv', phases)
save_csv('proof-files.csv', proofs)
save_csv('build-files.csv', build_files)
save_csv('endpoints.csv', endpoints)
save_json('audit.json', {'scope': 'Read-only artifact audit; no setup/prover/verifier invocation.',
    'all_70_retained_flags_true': True, 'all_70_proof_file_sizes_match': True,
    'all_35_paired_proofs_byte_identical': True, 'all_three_measured_proofs_per_case_identical': True,
    'warmups_identical_to_their_case': True, 'all_11_statements_independently_reconstructed': True,
    'all_11_headers_equal_across_arms': True, 'all_actual_counts_rows_terms_ports_keccak_match': True,
    'all_frozen_build_files_unchanged_and_tracked_source_commit_hashes_match': True,
    'negative_scope': 'Only first public packet tag 89 to 88; not an independently mutated semantic output/root.',
    'legacy_report_label': 'Original report baseline_commit=1ac228... is a preserved historical driver label, not the actual build source. Manifests bind 0875ad4/72af849.',
    'limitations': ['Acceptance is retained harness evidence, not this audit re-verifying cryptographically.',
        'Header equality is checked, without compiled-key/inferred-view reconstruction.',
        'The original and gas panels are separate process contexts and are not pooled.',
        'Tracked build-source hashes are checked against their immutable published commits; mutable worktree changes after measurement are recorded separately.'],
    'inputs': [record(PAIR / 'root-manifest.json'), record(recipe), record(BASE / 'storage-matched-gas-analysis/catalogue.json')]
        + [record(PAIR / f'{panel}-root-parity.json') for panel in ['original', 'gas']]
        + [record(PAIR / f'{panel}-{arm}/{name}.json') for panel in ['original', 'gas'] for arm in ['baseline', 'candidate'] for name in ['report', 'validation', 'runs']]
        + [record(path) for path in sorted({spec[key] for spec in manifest['cases'] for key in ['claim', 'witness']})],
    'cases': cases})
print(json.dumps(cases, indent=2))
