#!/usr/bin/env python3
"""Frozen409 proof of actual tx0/tx2 message cuts; tx1 omitted, not a block proof."""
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
    'source': '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd',
    'boundaries': '28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d',
    'tx0_witness': '9e7d78e136c478ff7d9ecab6319b527e1e2dbb2573922916cae3acfcc7ef8987',
    'tx2_witness': 'a25c95d042a71d5fbdb1f14eb311cf304c0e603a6ce5a29369d5d7e0d4ad630f',
}
HELPERS = {
    'message_claim.rs': '0bdec20a3d5293a37f6186a27838ba57b33b419411d0828218fb679566889f3d',
    'tx0_guarded_replay_run.py': '9c801585851240de6bd1edc75909c099274997d123dc78774bc658b742655c05',
}
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel',
           'serde_json': 'serde_json', 'sha2': 'sha2'}


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ('runtime-manifest', 'source', 'boundaries', 'tx0-witness',
                  'tx2-witness', 'output'):
        parser.add_argument('--' + field, type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    require(not output.exists() and output != ROOT and ROOT not in output.parents,
            'fresh artifact output outside this Git checkout is required')
    inputs = {name: getattr(args, name).resolve() for name in PINS}
    for name, path in inputs.items():
        require(digest(path) == PINS[name], f'{name} input hash differs')
    helpers = {name: ROOT / 'benchmarks/real-transactions' / name for name in HELPERS}
    for name, path in helpers.items():
        require(digest(path) == HELPERS[name], f'{name} helper hash differs')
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
    driver = ROOT / 'benchmarks/real-transactions/message_pair_proof.rs'
    output.mkdir(parents=True, exist_ok=False)
    executable = output / 'message-pair-proof'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    phases = [('compile_driver', command), ('prove_verify_actual_pair',
              [str(executable), *[str(inputs[name]) for name in PINS], str(output / 'proof')])]
    manifest = dict(
        schema_version=1, scope=__doc__, completed=False,
        transaction_indices=[0, 2], omitted_transaction_indices=[1], contiguous_prefix=False,
        full_block_validity=False, outer_transitions_verified_here=False,
        runtime_manifest_path=str(args.runtime_manifest.resolve()),
        runtime_manifest_sha256=RUNTIME_SHA, compiled_source_commit=CORE_SOURCE,
        driver_source_commit=subprocess.check_output(
            ['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        driver_sha256=digest(driver), runner_sha256=digest(__file__),
        helpers={name: dict(path=str(path), sha256=HELPERS[name])
                 for name, path in helpers.items()},
        inputs={name: dict(path=str(path), sha256=PINS[name]) for name, path in inputs.items()},
        libraries=runtime['libraries'], compiler_environment=flags,
        commands={phase: cmd for phase, cmd in phases},
        workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        no_backend_rebuild=True, no_regather=True, no_synthetic_frames=True,
        timing_scope='one correctness gate, no warm/repeated performance claim', runs=[])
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
            str(path.relative_to(output)): digest(path) for path in (output / 'proof').iterdir()}
        manifest['completed'] = True
    except BaseException:
        manifest['completed'] = False
        raise
    finally:
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, transaction_indices=[0, 2], contiguous_prefix=False,
                         output=str(output), no_backend_rebuild=True)))


if __name__ == '__main__':
    main()
