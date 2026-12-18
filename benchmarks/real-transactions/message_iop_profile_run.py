#!/usr/bin/env python3
"""Actual historical-message IOP profile; three untraced samples and one diagnostic."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import time

# Reuse the already checked foreground-child cancellation/reaping implementation.
from tx0_guarded_replay_run import CORE_SOURCE, ROOT, RUNTIME_SHA, digest, interrupted, require, run

PINS = {
    'original': dict(source='7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd',
                     witness='9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987',
                     reference_proof='72988d10f3dfff9beb5df33cf984e4d6b5092a24dc7d5914608a6e60a9fcf95f'),
    'guarded': dict(source='4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e',
                    witness='9d3c50504ac1f460e941f905f718f28fe48f90d982c3edb841adf21e7d27e22f',
                    reference_proof='0516f53cf0c3c0db1409a758317ed96cbaf1dfe611ebae73cee9914f866a3c00'),
}
WORKER_SHA = 'c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff'
TRACE_SHA = '332e09995ae0150393d51633d8874176c6607af9c8cb7f5d87d074ffa6dc72f2'
SUPPORT_SHA = '9c801585851240de6bd1edc75909c099274997d123dc78774bc658b742655c05'
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel', 'rayon': 'rayon',
           'serde_json': 'serde_json', 'sha2': 'sha2', 'tracing': 'tracing'}


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mode', choices=PINS, required=True)
    for name in ('runtime-manifest', 'source', 'witness', 'reference-proof', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--worker', type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    require(not output.exists() and output != ROOT and ROOT not in output.parents,
            'fresh artifact output outside the Git checkout is required')
    inputs = {name: getattr(args, name).resolve() for name in PINS[args.mode]}
    for name, expected in PINS[args.mode].items():
        require(digest(inputs[name]) == expected, f'{name} historical input hash differs')
    if args.mode == 'guarded':
        require(args.worker is not None and digest(args.worker) == WORKER_SHA,
                'guarded mode requires the checked appended worker')
        inputs['worker'] = args.worker.resolve()
    else:
        require(args.worker is None, 'original mode must not append a worker')
    require(digest(args.runtime_manifest) == RUNTIME_SHA, 'frozen409 manifest hash differs')
    runtime = json.loads(args.runtime_manifest.read_bytes())
    require(runtime.get('completed') and runtime['compiled_source_commit'] == CORE_SOURCE
            and runtime['source_commit'] == CORE_SOURCE and len(runtime['libraries']) == 92,
            'frozen runtime identity/population differs')
    environment = runtime['compiler_environment']
    require('pclmulqdq' in environment['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
            and 'target-cpu=native' in environment['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS'],
            'frozen runtime lacks accepted native flags')
    libraries = {}
    for entry in runtime['libraries']:
        require(digest(entry['frozen']) == entry['sha256'], f"library changed: {entry['target']}")
        if entry['target'] in ALIASES.values():
            require(entry['target'] not in libraries, 'ambiguous selected frozen library')
            libraries[entry['target']] = Path(entry['frozen'])
    require(set(libraries) == set(ALIASES.values()), 'required frozen library missing')
    driver = ROOT / 'benchmarks/real-transactions/message_iop_profile.rs'
    trace = ROOT / 'benchmarks/common-layer-profile/support/profile.rs'
    support = ROOT / 'benchmarks/real-transactions/tx0_guarded_replay_run.py'
    require(digest(trace) == TRACE_SHA and digest(support) == SUPPORT_SHA,
            'trace/cancellation support source changed')
    output.mkdir(parents=True, exist_ok=False)
    executable = output / 'message-iop-profile'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    manifest = dict(schema_version=1, scope=__doc__, completed=False, mode=args.mode,
                    input_profile='historical original897' if args.mode == 'original' else 'restricted Shanghai898',
                    compiled_source_commit=CORE_SOURCE, runtime_manifest_sha256=RUNTIME_SHA,
                    driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
                    source_files={str(p.relative_to(ROOT)): digest(p) for p in (driver, Path(__file__), trace, support)},
                    inputs={name: dict(path=str(path), sha256=digest(path)) for name, path in inputs.items()},
                    libraries=runtime['libraries'], compiler_environment=environment,
                    compile_command=command, workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
                    no_backend_rebuild=True, samples=dict(warmup=1, untraced=3, separately_traced=1),
                    io_scope='proof/report artifacts written outside measured intervals; progress logs outside producer/verify timers',
                    throughput_claim=False, osaka_or_block_validity_claim=False, runs=[])
    execute = [str(executable), args.mode, str(inputs['source']),
               str(inputs['worker']) if args.mode == 'guarded' else '-',
               str(inputs['witness']), str(inputs['reference_proof']), str(output / 'result')]
    try:
        for phase, cmd in [('compile_driver', command), ('actual_message_profile', execute)]:
            start = time.monotonic()
            with (output / f'{phase}.log').open('w') as log:
                code, rss = run(cmd, log)
            manifest['runs'].append(dict(phase=phase, returncode=code, seconds=time.monotonic()-start,
                                         peak_rss_kib=rss))
            if executable.exists():
                manifest['executable_sha256'] = digest(executable)
            (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
            require(code == 0, f"{phase} failed; see {output / (phase + '.log')}")
        manifest['outputs_sha256'] = {str(p.relative_to(output)): digest(p) for p in (output / 'result').iterdir()}
        manifest['completed'] = True
    except BaseException:
        manifest['completed'] = False
        raise
    finally:
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, mode=args.mode, output=str(output), throughput_claim=False)))


if __name__ == '__main__':
    main()
