#!/usr/bin/env python3
"""Validate the actual canonical export and replay the checked strongest header.

No backend is rebuilt. T2 and repeated transport are separate correctness modes
over exactly the same source catalogue, generated rows and public boundary.
"""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess

ROOT = Path(__file__).resolve().parents[2]
REPLAY = ROOT / 'benchmarks/word-chiplets/rlp-header-replay'
SHARED = ['declare_immutable_input_anchor', 'declare_immutable_input_1', 'declare_immutable_input_16']
OMITTED = ['helper_type2_header_counted_data', 'helper_type2_nonce_gas_counted_data',
           'helper_type2_fee_value_counted_data']
RESOURCE_BODIES = ['input_byte_count_begin_empty', 'input_byte_count_begin_nonempty',
                   'input_byte_count_more_cells', 'input_byte_count_final_cell']
HEADER_ROOT = 'helper_type2_access_counted_data'


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--t2-runtime', type=Path, required=True)
    parser.add_argument('--repeated-runtime', type=Path, required=True)
    parser.add_argument('--old-catalogue', type=Path, required=True)
    parser.add_argument('--old-snapshot', type=Path, required=True)
    parser.add_argument('--header-reference', type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    environment = dict(os.environ, RAYON_NUM_THREADS='4')
    commands = []

    def run(command, cwd=ROOT, label='command'):
        record = {'command': list(map(str, command)), 'cwd': str(cwd), 'label': label}
        with (output / f'{len(commands):03d}-{label}.log').open('w') as log:
            process = subprocess.Popen(command, cwd=cwd, env=environment, stdout=log,
                                       stderr=subprocess.STDOUT, preexec_fn=cap)
            record['pid'] = process.pid
            print(json.dumps({'event': 'start', **record}), flush=True)
            try:
                code = process.wait()
            except BaseException:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                raise
            record.update(exit_code=code, reaped=True)
            commands.append(record)
            (output / 'commands.json').write_text(json.dumps(commands, indent=2) + '\n')
            assert code == 0, record

    lean_root = ROOT / 'ZoltraakEVM'
    ordered, visiting, done = [], set(), set()

    def visit(module):
        if module in done:
            return
        assert module not in visiting, module
        path = lean_root / (module.replace('.', '/') + '.lean')
        if not path.exists():
            return  # Lean's own precompiled standard library.
        visiting.add(module)
        for line in path.read_text().splitlines():
            if line.startswith('import '):
                for dependency in line.removeprefix('import ').split():
                    visit(dependency)
        visiting.remove(module)
        done.add(module)
        ordered.append(module)

    visit('ExportWordDsl')
    for module in ordered:
        if module == 'ExportWordDsl':
            continue
        path = Path(module.replace('.', '/') + '.lean')
        target = lean_root / '.lake/build/lib/lean' / path.with_suffix('.olean')
        target.parent.mkdir(parents=True, exist_ok=True)
        run(['lake', 'env', 'lean', '-o', str(target), str(path)], lean_root, 'lean')
    catalogue = output / 'catalogue.json'
    run(['lake', 'env', 'lean', '--run', 'ExportWordDsl.lean', str(catalogue)], lean_root, 'export')
    old = json.loads(args.old_catalogue.read_text())
    sources = json.loads(catalogue.read_text())
    reference = json.loads((args.header_reference / 'sources.json').read_text())
    assert len(old) == 379 and len(sources) == 415 and len(reference) == 42
    assert sources[:379] == old
    by_name = {source['name']: source for source in sources}
    assert len(by_name) == 415
    reference_names = {source['name']: source for source in reference}
    providers = collections.defaultdict(list)
    for source in reference:
        if source['callable'] is not None:
            providers[source['callable']['name']].append(source)
    closure, pending = set(), collections.deque([HEADER_ROOT] + RESOURCE_BODIES)
    while pending:
        name = pending.popleft()
        if name in closure:
            continue
        closure.add(name)
        for call in reference_names[name]['calls']:
            assert call['callee'] in providers
            pending.extend(source['name'] for source in providers[call['callee']])
    assert len(closure) == 36
    assert sources[379:] == [source for source in reference if source['name'] in closure]
    assert all(name not in by_name for name in OMITTED)
    assert all(by_name[name] == reference_names[name] for name in SHARED)
    assert all(sum(source['name'] == name for source in sources) == 1 for name in SHARED)
    runtime_records = {}

    def libraries(path, expected):
        manifest = json.loads(path.read_text())
        commit = manifest.get('compiled_source_commit', manifest.get('source_commit'))
        assert commit == expected
        result = {}
        for library in manifest['libraries']:
            assert sha(library['frozen']) == library['sha256'], library['frozen']
            if library['target'] in ['rcs', 'serde_json', 'experimental_parallel']:
                assert library['target'] not in result
                result[library['target']] = library['frozen']
        runtime_records[expected] = {'manifest': str(path), 'sha256': sha(path), 'libraries': result}
        return result

    t2 = libraries(args.t2_runtime, '99ec1fc18c860e350a992952f55d17d413d8bca1')

    def compile_driver(source, target, selected, label):
        command = ['rustc', '--edition=2024', '-O', str(source), '-o', str(target),
                   '-L', f'dependency={Path(selected["rcs"]).parent}']
        for alias, name in [('rcs', 'rcs'), ('serde_json', 'serde_json'), ('parallel', 'experimental_parallel')]:
            command += ['--extern', f'{alias}={selected[name]}']
        run(command, label=label)

    for name in ['catalogue_snapshot', 'catalogue_layouts']:
        executable = output / name
        compile_driver(ROOT / 'benchmarks/word-chiplets' / f'{name}.rs', executable, t2, name)
        run([str(executable), str(catalogue), str(output / f'{name}.json')], label=name)
    snapshot = json.loads((output / 'catalogue_snapshot.json').read_text())
    old_snapshot = json.loads(args.old_snapshot.read_text())
    assert len(snapshot) == 415 and len(old_snapshot) == 379
    assert snapshot[:379] == old_snapshot
    layouts = json.loads((output / 'catalogue_layouts.json').read_text())
    assert layouts['source_count'] == 415
    fixtures = output / 'rlp-fixtures.json'
    access = output / 'access-fixtures.json'
    run(['python3', str(REPLAY / 'make-fixtures.py'), '--output', str(fixtures)], label='rlp-fixtures')
    run(['python3', str(REPLAY / 'make-access-fixtures.py'), '--output', str(access)], label='access-fixtures')
    assert sha(fixtures) == sha(args.header_reference / 'rlp-fixtures.json')
    assert sha(access) == sha(args.header_reference / 'access-fixtures.json')
    fee = ROOT / 'benchmarks/word-chiplets/tx-header-replay/mainnet-18884864-tx0.json'
    modes = {}
    for mode, selected in [('t2', t2), ('repeated', libraries(args.repeated_runtime, '6e76228a60c9d9e8301d9d367de0d2d4b3a33788'))]:
        directory = output / f'{mode}-driver'
        directory.mkdir()
        for name in ['replay.rs', 'counted-replay.rs', 'access-trace.rs']:
            shutil.copy2(REPLAY / name, directory / name)
        text = (REPLAY / 'access-replay.rs').read_text()
        # Report-only label correction: the original driver describes its
        # 36-record standalone predecessor, not the canonical 379-record prefix.
        assert text.count('"preserved_prior_source_bodies":36') == 1
        text = text.replace('"preserved_prior_source_bodies":36',
                            '"fixture_prior_standalone_source_bodies":36,"preserved_canonical_source_bodies":379')
        if mode == 'repeated':
            assert text.count('.with_staged_native_bypass()') == 2
            text = text.replace('.with_staged_native_bypass()', '.with_repeated_blocks()?')
        source = directory / 'access-replay.rs'
        source.write_text(text)
        executable = directory / 'replay'
        compile_driver(source, executable, selected, f'{mode}-compile')
        result = output / mode
        run([str(executable), str(catalogue), str(fixtures), str(access), str(fee), str(result), 'proof'], label=f'{mode}-proof')
        report = json.loads((result / 'report.json').read_text())
        assert report['source_bodies'] == 415 and report['preserved_canonical_source_bodies'] == 379
        assert report['positive_proof']['accepted']
        assert len(report['rejection_controls']) == 24
        assert all(control['generated_false_proof'] and control['rejected'] for control in report['rejection_controls'])
        for name in ['rows.json', 'boundary.json']:
            assert (result / name).read_bytes() == (args.header_reference / name).read_bytes(), name
        modes[mode] = {'report': report, 'driver_sha256': sha(source), 'executable_sha256': sha(executable),
                       'proof_sha256': sha(result / 'access-counted.proof'),
                       'rows_sha256': sha(result / 'rows.json'), 'boundary_sha256': sha(result / 'boundary.json')}
    assert modes['t2']['rows_sha256'] == modes['repeated']['rows_sha256']
    assert modes['t2']['boundary_sha256'] == modes['repeated']['boundary_sha256']
    result = {'scope': 'canonical source/layout/image integration and conditional strongest-header correctness; no performance or full transaction-admission claim',
              'catalogue_sources': 415, 'old_source_layout_image_records_exact': 379,
              'new_source_bodies': 36, 'callable_provider_bodies': 32, 'resource_protocol_bodies': 4,
              'new_source_names': [source['name'] for source in sources[379:]],
              'shared_provider_names': SHARED, 'omitted_weaker_caller_names': OMITTED,
              'shared_provider_source_records_including_roles_exact': True,
              'lean_modules_compiled': ordered[:-1], 'runtime_records': runtime_records, 'modes': modes,
              'workers': {'native': 4, 'rayon_environment': 4}, 'address_space_cap_bytes': 24 << 30,
              'no_backend_build': True, 'cross_mode_proof_identity_claimed': False,
              'commands': commands, 'files': {str(path.relative_to(output)): sha(path)
                  for path in sorted(output.rglob('*')) if path.is_file()}}
    (output / 'validation.json').write_text(json.dumps(result, indent=2) + '\n')


if __name__ == '__main__':
    def interrupted(signum, frame):
        raise KeyboardInterrupt(f'signal {signum}')
    signal.signal(signal.SIGTERM, interrupted)
    main()
