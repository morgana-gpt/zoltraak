#!/usr/bin/env python3
"""Replay actual cuts0/1 into guarded898 and prove one aggregate; no outer fees/block claim."""
import argparse
import json
import os
from pathlib import Path
import resource
import signal
import subprocess

from tx0_guarded_replay_run import (
    CORE_SOURCE, ROOT, RUNTIME_SHA, digest, require,
)
from verify_message_batch_run import cancel, run

PINS = {
    'base': '1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421',
    'worker': 'c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff',
    'boundaries': '28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d',
    'plan0': 'aec66ffe114c130193002a03c6354c5000a06e529f9c7086e99882d046a477b4',
    'plan1': '621a0b8cf5cf5a5bdd1864bac3f867e3788618c85e930e290d453cad4fece63c',
}
HELPERS = {
    'message_claim.rs': '0bdec20a3d5293a37f6186a27838ba57b33b419411d0828218fb679566889f3d',
    'tx0_guarded_replay_run.py': '9c801585851240de6bd1edc75909c099274997d123dc78774bc658b742655c05',
    'verify_message_batch_run.py': '4897ec89880f890c255b124c12b090f9ab09ecb40b96e4657ba4f5f22dee99c1',
}
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel',
           'serde_json': 'serde_json', 'sha2': 'sha2'}


def main():
    signal.signal(signal.SIGTERM, cancel)
    signal.signal(signal.SIGINT, cancel)
    reserve, total_cap = 512 << 20, 24 << 30
    resource.setrlimit(resource.RLIMIT_AS, (reserve, total_cap))
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ('runtime-manifest', 'base', 'guarded', 'worker', 'guard-manifest',
                  'boundaries', 'plan0', 'plan1', 'output'):
        parser.add_argument('--' + field, type=Path, required=True)
    parser.add_argument('--guarded-sha256', required=True,
                        help='independently reviewed fixed1ed overlay output hash; not a witness claim')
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
    approved = args.guarded_sha256
    require(len(approved) == 64 and all(c in '0123456789abcdef' for c in approved),
            'reviewed guarded hash must be64 lowercase hex digits')
    require(digest(args.guarded) == approved, 'reviewed guarded source hash differs')
    guard_manifest = json.loads(args.guard_manifest.read_bytes())
    require(guard_manifest['original_json_sha256'] == PINS['base']
            and guard_manifest['restricted_json_sha256'] == approved
            and guard_manifest['original_lean_definitions'] == 855
            and guard_manifest['historical_linked_definitions'] == 897
            and guard_manifest['appended_worker_index'] == 897,
            'guard manifest is not the fixed1ed/source-stable898 overlay')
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
    driver = ROOT / 'benchmarks/real-transactions/message_prefix_pair_proof.rs'
    output.mkdir(parents=True, exist_ok=False)
    executable = output / 'message-prefix-pair-proof'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    replay_proof = [str(executable), str(inputs['base']), str(args.guarded.resolve()), approved,
                    str(inputs['worker']), str(args.guard_manifest.resolve()),
                    str(inputs['boundaries']), str(inputs['plan0']), str(inputs['plan1']),
                    str(output / 'proof')]
    phases = [('compile_driver', command), ('replay_validate_prove_verify_prefix', replay_proof)]
    manifest = dict(
        schema_version=1, scope=__doc__, completed=False, transaction_indices=[0, 1],
        allocator_chain=[1, 295, 532], reviewed_guarded_sha256=approved,
        guarded_source_path=str(args.guarded.resolve()), guard_manifest_path=str(args.guard_manifest.resolve()),
        guard_manifest_sha256=digest(args.guard_manifest),
        runtime_manifest_path=str(args.runtime_manifest.resolve()), runtime_manifest_sha256=RUNTIME_SHA,
        compiled_source_commit=CORE_SOURCE, compiler_environment=flags,
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        driver_sha256=digest(driver), runner_sha256=digest(__file__),
        helpers={name: dict(path=str(path), sha256=HELPERS[name]) for name, path in helpers.items()},
        inputs={name: dict(path=str(path), sha256=PINS[name]) for name, path in inputs.items()},
        libraries=runtime['libraries'], commands={phase: cmd for phase, cmd in phases},
        workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        no_backend_rebuild=True, no_trace_regather=True, old_physical_frames_loaded=False,
        between_cut_fees_prepayment_verified=False, full_block_validity=False, osaka_validity=False,
        timing_scope='one correctness gate only; no benchmark or throughput claim', runs=[])
    try:
        for phase, cmd in phases:
            run(cmd, output / f'{phase}.log', 600, total_cap - reserve,
                dict(os.environ, RAYON_NUM_THREADS='4'), manifest, output, phase)
            if executable.exists():
                manifest['executable_sha256'] = digest(executable)
            (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        manifest['outputs_sha256'] = {
            str(path.relative_to(output)): digest(path)
            for path in (output / 'proof').rglob('*') if path.is_file()}
        manifest['completed'] = True
        manifest['all_started_children_reaped'] = True
    except BaseException:
        manifest['completed'] = False
        raise
    finally:
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, transaction_indices=[0, 1], output=str(output),
                         between_cut_fees_prepayment_verified=False, full_block_validity=False)))


if __name__ == '__main__':
    main()
