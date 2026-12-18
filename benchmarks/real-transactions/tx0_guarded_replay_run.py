#!/usr/bin/env python3
"""One frozen409 guarded898 tx0 recipe replay/closure gate; no key/proof/regather."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import time

ROOT = Path(__file__).resolve().parents[2]
CORE_SOURCE = '40975fb1eab0be883f924073c25b926482462bd1'
RUNTIME_SHA = '91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48'
PINS = {
    'original': '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd',
    'guarded': '4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e',
    'worker': 'c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff',
    'plan': 'aec66ffe114c130193002a03c6354c5000a06e529f9c7086e99882d046a477b4',
    'baseline_witness': '9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987',
}
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel',
           'serde_json': 'serde_json', 'sha2': 'sha2'}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with Path(path).open('rb') as source:
        return hashlib.file_digest(source, 'sha256').hexdigest()


def interrupted(*_):
    raise KeyboardInterrupt


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def run(command, log):
    """Exactly one foreground request; terminate and reap its whole group."""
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
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ('runtime-manifest', 'original', 'guarded', 'worker', 'plan',
                  'baseline-witness', 'output'):
        parser.add_argument('--' + field, type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    require(not output.exists() and output != ROOT and ROOT not in output.parents,
            'fresh artifact output outside this Git checkout is required')
    inputs = {name: getattr(args, name).resolve() for name in PINS}
    for name, path in inputs.items():
        require(digest(path) == PINS[name], f'{name} input hash differs')
    require(digest(args.runtime_manifest) == RUNTIME_SHA, 'frozen runtime manifest hash differs')
    runtime = json.loads(args.runtime_manifest.read_bytes())
    require(runtime.get('completed') and runtime['source_commit'] == CORE_SOURCE
            and runtime['compiled_source_commit'] == CORE_SOURCE
            and len(runtime['libraries']) == 92, 'frozen409 runtime identity/population differs')
    flags = runtime['compiler_environment']
    require('pclmulqdq' in flags['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
            and 'target-cpu=native' in flags['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS'],
            'frozen runtime is missing the accepted native field flags')
    libraries = {}
    for record in runtime['libraries']:
        require(digest(record['frozen']) == record['sha256'],
                f"frozen library hash differs: {record['target']}")
        if record['target'] in ALIASES.values():
            require(record['target'] not in libraries, 'duplicate selected library target')
            libraries[record['target']] = Path(record['frozen'])
    require(set(libraries) == set(ALIASES.values()), 'required frozen library alias missing')
    driver = ROOT / 'benchmarks/real-transactions/tx0_guarded_replay.rs'
    output.mkdir(parents=True, exist_ok=False)
    executable = output / 'tx0-guarded-replay'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    manifest = dict(schema_version=1, scope=__doc__, completed=False,
                    compiled_source_commit=CORE_SOURCE,
                    runtime_manifest_path=str(args.runtime_manifest.resolve()),
                    runtime_manifest_sha256=RUNTIME_SHA,
                    driver_source_commit=subprocess.check_output(
                        ['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
                    driver_sha256=digest(driver), runner_sha256=digest(__file__),
                    inputs={name: dict(path=str(path), sha256=PINS[name]) for name, path in inputs.items()},
                    libraries=runtime['libraries'], compiler_environment=flags,
                    compile_command=command, workers=dict(native=4, rayon=4),
                    address_space_cap_bytes=24 << 30, no_backend_rebuild=True,
                    no_regather=True, no_key=True, no_proof=True, runs=[])
    phases = [('compile_driver', command), ('replay_validate_guarded_message',
              [str(executable), *[str(inputs[name]) for name in PINS], str(output / 'message')])]
    try:
        for phase, cmd in phases:
            start = time.monotonic()
            with (output / f'{phase}.log').open('w') as log:
                code, rss = run(cmd, log)
            manifest['runs'].append(dict(phase=phase, returncode=code,
                                         seconds=time.monotonic()-start, peak_rss_kib=rss))
            if executable.exists():
                manifest['executable_sha256'] = digest(executable)
            (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
            require(code == 0, f"{phase} failed; see {output / (phase + '.log')}")
        manifest['outputs_sha256'] = {
            str(path.relative_to(output)): digest(path) for path in (output / 'message').iterdir()}
        manifest['completed'] = True
    except BaseException:
        manifest['completed'] = False
        raise
    finally:
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(output), no_proof=True, no_regather=True)))


if __name__ == '__main__':
    main()
