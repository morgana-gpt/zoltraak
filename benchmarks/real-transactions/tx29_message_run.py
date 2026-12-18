#!/usr/bin/env python3
"""One source-pinned tx29 MessagePlan witness generation/validation, without a proof."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess

ROOT = Path(__file__).resolve().parents[2]
INPUT_SHA = 'b252921232dfdea6ac380680f5e5e4a1df15369c14a2422ae882915ded732b7e'
SOURCE_SHA = '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd'
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel', 'serde': 'serde',
           'serde_json': 'serde_json', 'sha2': 'sha2'}


def digest(path):
    with Path(path).open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def interrupted(*_):
    raise KeyboardInterrupt


def run(command, log):
    child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                             env=dict(os.environ, RAYON_NUM_THREADS='4'),
                             start_new_session=True, preexec_fn=cap)
    try:
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        return child.returncode, usage.ru_maxrss
    except BaseException:
        term = signal.signal(signal.SIGTERM, signal.SIG_IGN)
        interrupt = signal.signal(signal.SIGINT, signal.SIG_IGN)
        try:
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
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--runtime-manifest', required=True, type=Path)
    p.add_argument('--compiled-source', required=True)
    p.add_argument('--source', required=True, type=Path)
    p.add_argument('--input', required=True, type=Path)
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    output = args.output.resolve()
    if output == ROOT or ROOT in output.parents:
        raise ValueError('Generated frame/recipe artifacts must stay outside Git')
    output.mkdir(parents=True, exist_ok=False)
    assert digest(args.source) == SOURCE_SHA
    assert digest(args.input) == INPUT_SHA
    runtime = json.loads(args.runtime_manifest.read_text())
    actual_source = runtime.get('source_commit', runtime.get('compiled_source_commit'))
    assert actual_source == args.compiled_source and len(actual_source) == 40
    assert actual_source != '74f7da4fa67f2c29d69c0b5fbdc71f8851c16675', 'old normalization is forbidden'
    flags = runtime['compiler_environment']
    assert 'pclmulqdq' in flags['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
    assert 'target-cpu=native' in flags['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS']
    libraries = {}
    for record in runtime['libraries']:
        assert digest(record['frozen']) == record['sha256'], record['target']
        if record['target'] in ALIASES.values():
            assert record['target'] not in libraries
            libraries[record['target']] = Path(record['frozen'])
    assert set(libraries) == set(ALIASES.values())
    executable = output / 'tx29-message-plan'
    driver = ROOT / 'benchmarks/real-transactions/tx29_message_plan.rs'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    manifest = dict(schema_version=1, scope=__doc__, no_proof=True, no_backend_rebuild=True,
                    compiled_source=actual_source, runtime_manifest_sha256=digest(args.runtime_manifest),
                    driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
                    driver_sha256=digest(driver), runner_sha256=digest(__file__),
                    source_path=str(args.source), source_sha256=SOURCE_SHA,
                    input_path=str(args.input), input_sha256=INPUT_SHA,
                    workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
                    compile_command=command, runs=[])
    phases = [('compile_driver', command),
              ('generate_validate_actual_message', [str(executable), str(args.source), str(args.input), str(output / 'message')])]
    for phase, cmd in phases:
        with (output / f'{phase}.log').open('w') as log:
            status, rss = run(cmd, log)
        manifest['runs'].append(dict(phase=phase, returncode=status, peak_rss_kib=rss))
        if executable.exists():
            manifest['executable_sha256'] = digest(executable)
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        if status:
            raise RuntimeError((output / f'{phase}.log').read_text())
    manifest['outputs_sha256'] = {str(path.relative_to(output)): digest(path)
                                  for path in (output / 'message').iterdir()}
    manifest['completed'] = True
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(output), no_proof=True)))


if __name__ == '__main__':
    main()
