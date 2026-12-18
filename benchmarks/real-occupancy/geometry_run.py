#!/usr/bin/env python3
"""Compile exact exporter source and validate one archive or unmodified retained recipe; no proofs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess

ROOT = Path(__file__).resolve().parents[2]
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel', 'rayon': 'rayon',
           'serde': 'serde', 'serde_json': 'serde_json', 'zoltraak_witness_runtime': 'zoltraak_witness_runtime'}
PINNED = '74f7da4fa67f2c29d69c0b5fbdc71f8851c16675'


def digest(path):
    with Path(path).open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def interrupted(*_):
    raise KeyboardInterrupt


def run(command, log):
    child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                             env=dict(os.environ, RAYON_NUM_THREADS='4'), preexec_fn=cap,
                             start_new_session=True)
    try:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        return child.returncode, usage.ru_maxrss
    except BaseException:
        term = signal.signal(signal.SIGTERM, signal.SIG_IGN)
        interrupt = signal.signal(signal.SIGINT, signal.SIG_IGN)
        try:
            # rustc may have an attached linker: terminate the complete session,
            # then force cleanup of descendants even if the direct child exits.
            try:
                os.killpg(child.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                pass
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            finally:
                child.wait()
        finally:
            signal.signal(signal.SIGTERM, term)
            signal.signal(signal.SIGINT, interrupt)
        raise


def main():
    signal.signal(signal.SIGTERM, interrupted); signal.signal(signal.SIGINT, interrupted)
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--runtime-manifest', type=Path, required=True)
    p.add_argument('--source', type=Path, required=True)
    inputs = p.add_mutually_exclusive_group(required=True)
    inputs.add_argument('--witness', type=Path)
    inputs.add_argument('--plan', type=Path)
    p.add_argument('--output', type=Path, required=True)
    args = p.parse_args()
    output = args.output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError('Generated data must stay outside the checkout')
    output.mkdir(parents=True, exist_ok=False)
    runtime = json.loads(args.runtime_manifest.read_text())
    assert runtime.get('source_commit', runtime.get('compiled_source_commit')) == PINNED
    assert len(runtime['libraries']) == 92
    assert 'pclmulqdq' in runtime['compiler_environment']['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
    assert 'target-cpu=native' in runtime['compiler_environment']['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS']
    libraries = {}
    for record in runtime['libraries']:
        assert digest(record['frozen']) == record['sha256'], record['target']
        if record['target'] in ALIASES.values():
            assert record['target'] not in libraries
            libraries[record['target']] = Path(record['frozen'])
    assert set(libraries) == set(ALIASES.values())
    assert digest(args.source) == '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd'
    data = args.plan if args.plan is not None else args.witness
    operation = 'regenerate-plan' if args.plan is not None else 'extract'
    pinned_data_sha = ('6e50fb1766ddbec4db6a74d2d963e2b06504b228092363604b0ceeeb0e9662e3'
                       if args.plan is not None else
                       '485c39f4c5d5e7e664e7068c44575ec84d40ff635819f667d65f98d72d86e121')
    assert digest(data) == pinned_data_sha
    executable = output / 'geometry-oracle'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(ROOT / 'benchmarks/real-occupancy/geometry_oracle.rs'), '-L',
               f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    source_paths = ['benchmarks/real-occupancy/geometry_oracle.rs', 'benchmarks/real-occupancy/geometry_run.py',
                    'src/programs/evm/visit_geometry.rs', 'src/programs/evm/validate.rs',
                    'src/description/projection.rs']
    manifest = dict(scope=__doc__, compiler_mode='standalone direct-source module, not a rebuilt rcs library',
                    frozen_runtime_source=PINNED, runtime_manifest_sha256=digest(args.runtime_manifest),
                    exporter_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
                    source_sha256={path: digest(ROOT / path) for path in source_paths},
                    source_path=str(args.source), source_sha=digest(args.source),
                    operation=operation, input_path=str(data), input_sha=digest(data),
                    compile=command, workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
                    no_proof=True, no_backend_rebuild=True, runs=[])
    phases = [('compile', command)]
    if args.plan is None:
        phases.append(('oracle', [str(executable)]))
    phases.append(('unmodified_retained_recipe' if args.plan is not None else 'existing_valid_message',
                   [str(executable), operation, str(args.source), str(data), str(output / 'extracted')]))
    for name, command in phases:
        with (output / f'{name}.log').open('w') as log:
            status, rss = run(command, log)
        manifest['runs'].append(dict(phase=name, returncode=status, peak_rss_kib=rss))
        if executable.exists():
            manifest['executable_sha256'] = digest(executable)
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        if status:
            raise RuntimeError((output / f'{name}.log').read_text())
    manifest['outputs_sha256'] = {str(path.relative_to(output)): digest(path) for path in (output / 'extracted').iterdir()}
    manifest['completed'] = True
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(output=str(output), completed=True, no_proof=True)))


if __name__ == '__main__':
    main()
