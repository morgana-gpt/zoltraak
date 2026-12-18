#!/usr/bin/env python3
"""Frozen409 old/fixed-resolver replay of saved tx0/tx2 plans; no key/proof/regather."""
import argparse
import json
from pathlib import Path
import signal
import subprocess
import time

from tx0_guarded_replay_run import (
    CORE_SOURCE, ROOT, RUNTIME_SHA, digest, interrupted, require, run,
)

PINS = {
    'old_source': '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd',
    'new_source': '1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421',
    'tx0_plan': 'aec66ffe114c130193002a03c6354c5000a06e529f9c7086e99882d046a477b4',
    'tx0_witness': '9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987',
    'tx2_plan': 'b4b80b37b98c84a1833ec85370f3133b5db50cfe849df52716c9718fabc7dcdf',
    'tx2_witness': 'a25c95d042a71d5fbdb1f14eb311cf304c0e603a6ce5a29369d5d7e0d4ad630f',
}
CANCEL_SHA = '9c801585851240de6bd1edc75909c099274997d123dc78774bc658b742655c05'
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel',
           'serde_json': 'serde_json', 'sha2': 'sha2'}


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ('runtime-manifest', 'old-source', 'new-source', 'tx0-plan',
                  'tx0-witness', 'tx2-plan', 'tx2-witness', 'output'):
        parser.add_argument('--' + field, type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    require(not output.exists() and output != ROOT and ROOT not in output.parents,
            'fresh artifact output outside this Git checkout is required')
    inputs = {name: getattr(args, name).resolve() for name in PINS}
    for name, path in inputs.items():
        require(digest(path) == PINS[name], f'{name} input hash differs')
    cancel_helper = ROOT / 'benchmarks/real-transactions/tx0_guarded_replay_run.py'
    require(digest(cancel_helper) == CANCEL_SHA, 'cancellation helper hash differs')
    require(digest(args.runtime_manifest) == RUNTIME_SHA,
            'frozen runtime manifest hash differs')
    runtime = json.loads(args.runtime_manifest.read_bytes())
    require(runtime.get('completed') and runtime['source_commit'] == CORE_SOURCE
            and runtime['compiled_source_commit'] == CORE_SOURCE
            and len(runtime['libraries']) == 92,
            'frozen409 runtime identity/population differs')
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
    driver = ROOT / 'benchmarks/real-transactions/message_resolver_replay.rs'
    output.mkdir(parents=True, exist_ok=False)
    executable = output / 'message-resolver-replay'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    phases = [('compile_driver', command), ('replay_validate_resolver_regressions',
              [str(executable), *[str(inputs[name]) for name in PINS], str(output / 'replay')])]
    manifest = dict(
        schema_version=1, scope=__doc__, completed=False, transaction_indices=[0, 2],
        runtime_manifest_path=str(args.runtime_manifest.resolve()),
        runtime_manifest_sha256=RUNTIME_SHA, compiled_source_commit=CORE_SOURCE,
        driver_source_commit=subprocess.check_output(
            ['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        driver_sha256=digest(driver), runner_sha256=digest(__file__),
        cancellation_helper=dict(path=str(cancel_helper), sha256=CANCEL_SHA),
        inputs={name: dict(path=str(path), sha256=PINS[name]) for name, path in inputs.items()},
        libraries=runtime['libraries'], compiler_environment=flags,
        commands={phase: cmd for phase, cmd in phases},
        workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        no_backend_rebuild=True, no_regather=True, no_key=True, no_proof=True,
        empty_code_path_exercised=False, full_block_validity=False, osaka_validity=False,
        timing_scope='correctness replay only; no performance comparison', runs=[])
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
            str(path.relative_to(output)): digest(path)
            for path in (output / 'replay').rglob('*') if path.is_file()}
        manifest['completed'] = True
    except BaseException:
        manifest['completed'] = False
        raise
    finally:
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, transaction_indices=[0, 2], output=str(output),
                         no_proof=True, no_regather=True)))


if __name__ == '__main__':
    main()
