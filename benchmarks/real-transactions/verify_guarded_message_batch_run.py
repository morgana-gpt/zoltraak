#!/usr/bin/env python3
"""Bounded fixed guarded898 verifier-only consumer, with optional actual0+1 extraction.

Extracted claims/counts are untrusted public inputs. Only final Verifier::verify
accepts them; no producer accepted flag, witness frame or prover is used.
"""
import argparse
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess

from verify_message_batch_run import (
    ROOT, ARTIFACT_ROOT, RUNTIME_SHA, CORE, ALIASES, LIMITS,
    require, sha, info, read, atomic_json, json_bytes, cancel, run,
)

SOURCE_SHA = 'b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322'
WORKER_SHA = 'c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff'
PROGRAM_ID = 'Digest([177, 114, 169, 47, 4, 205, 143, 182, 68, 234, 231, 107, 82, 72, 192, 123, 186, 43, 219, 75, 99, 88, 108, 40, 206, 187, 13, 151, 27, 199, 217, 245])'
HELPER_SHA = '4897ec89880f890c255b124c12b090f9ab09ecb40b96e4657ba4f5f22dee99c1'
GUARD_MANIFEST_SHA = 'ed630852f5ca4dcf9fb1fb47e34dbe61ce4e4ddc02365be2640e9c16e28c469f'
PREFIX_PINS = {
    'report.json': '78b2739e6a342cda122993fa71739076789b8a49fdba2cfc7c2ea7ea2480184f',
    'aggregate-validation.json': 'e9dffde848bf2bb1c349501d0eceaff47cc29552ff935a1cd4f75be863d97510',
    'header.json': 'df7efb6c17057676cc765ecb9e9f00029cae921c67c7d075fcdf08f3d0bd5d27',
    'proof.bin': '75857894b34207640e02f5e19812e1af9bef2374d7ea52aeedba7d2b12032c4c',
    'statement.json': '474c33877298a6e836d30454ba89826c571161386ae79a10b2a5313e1423cee5',
}


def public_inputs(args):
    if args.prefix_artifacts is None:
        require(all(getattr(args, name) is not None for name in LIMITS),
                'provide all --claims/--counts/--header/--proof, or --prefix-artifacts')
        raw = {name: read(getattr(args, name), cap) for name, cap in LIMITS.items()}
        return raw, dict(mode='explicit_untrusted_public_inputs',
                        files={name: info(getattr(args, name)) for name in LIMITS}), None
    require(all(getattr(args, name) is None for name in LIMITS),
            'prefix extraction and explicit inputs are mutually exclusive')
    base = args.prefix_artifacts.resolve()
    raw = {name: read(base / name, 16 << 20, pin) for name, pin in PREFIX_PINS.items()}
    report = json.loads(raw['report.json'])
    aggregate = json.loads(raw['aggregate-validation.json'])
    inventory = json.loads(read(args.guard_manifest, 16 << 20, GUARD_MANIFEST_SHA))
    require(report['transaction_indices'] == [0, 1] and report['guarded_sha256'] == SOURCE_SHA
            and report['worker_sha256'] == WORKER_SHA and report['program_id'] == PROGRAM_ID
            and inventory['restricted_json_sha256'] == SOURCE_SHA, 'pinned prefix source/index contract')
    components = inventory['components']
    require(len(components) == 855 and [x['original_lean_index'] for x in components] == list(range(855)),
            'pinned raw source-name directory')
    tail = report['rust_tail']['original_rust_names']
    require(len(tail) == 42, 'pinned fixed Rust-tail name directory')
    names = [x['name'] for x in components] + tail + ['native_ecrecover_success_aligned128_v1']
    require(all(type(name) is str and name for name in names) and len(set(names)) == 898,
            'source-name directory is not unique898')
    replays = report['replays']
    require(len(replays) == 2 and [x['transaction_index'] for x in replays] == [0, 1],
            'pinned prefix claim directory')
    claims = [x['independent_claim'] for x in replays]
    counts = []
    for replay in replays:
        active = replay['validation']['component_visits']
        require(set(active) <= set(names) and all(type(n) is int and 0 <= n < 2**32 for n in active.values()),
                'public active-name/count domain')
        counts.append([active.get(name, 0) for name in names])
    total = [sum(row[column] for row in counts) for column in range(898)]
    require(total == report['source_counts'] == aggregate['component_counts']
            and all(n < 2**32 for n in total), 'pinned public aggregate count directory')
    # Names/count maps and claims are extraction DATA, never validation authority.
    # In particular no report.accepted or local-validation flag is consulted.
    prepared = dict(claims=json_bytes(claims), counts=json_bytes(counts),
                    header=raw['header.json'], proof=raw['proof.bin'])
    metadata = dict(mode='pinned_prefix_untrusted_public_input_extraction', transaction_indices=[0, 1],
        fees_prepayment_linked=False, guard_manifest=info(args.guard_manifest, GUARD_MANIFEST_SHA),
        files={name: info(base / name, pin) for name, pin in PREFIX_PINS.items()},
        input_authority='None; final fixed-key verification decides acceptance; count-row decomposition only supplies aggregate counts')
    return prepared, metadata, json.loads(raw['statement.json'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--prefix-artifacts', type=Path,
                        help='directory containing actual0+1 report/header/proof files, not raw frames')
    for name in LIMITS:
        parser.add_argument('--' + name, type=Path)
    parser.add_argument('--source', type=Path, default=ARTIFACT_ROOT / 'block-path/corrected-guarded-source-v2/restricted-shanghai.json')
    parser.add_argument('--worker', type=Path, default=ARTIFACT_ROOT / 'block-path/ecrecover-source-gate-v2/ecrecover-worker.json')
    parser.add_argument('--guard-manifest', type=Path, default=ARTIFACT_ROOT / 'block-path/corrected-guarded-source-v2/guard-manifest.json')
    parser.add_argument('--runtime-manifest', type=Path, default=ARTIFACT_ROOT / 'block-path/message-runtime-v1/runtime-manifest.json')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--timeout-seconds', type=int, default=180)
    args = parser.parse_args()
    require(1 <= args.timeout_seconds <= 600, 'bounded per-phase timeout is1..600 seconds')
    for signum in (signal.SIGINT, signal.SIGTERM):
        signal.signal(signum, cancel)
    reserve, total_cap = 512 << 20, 24 << 30
    resource.setrlimit(resource.RLIMIT_AS, (reserve, total_cap))
    output = args.output.resolve()
    require(ARTIFACT_ROOT in output.parents and not output.exists(), 'fresh external HDD output required')
    helper_info = info(Path(__file__).with_name('verify_message_batch_run.py'), HELPER_SHA)
    source_info, worker_info = info(args.source, SOURCE_SHA), info(args.worker, WORKER_SHA)
    runtime_info = info(args.runtime_manifest, RUNTIME_SHA)
    runtime = json.loads(read(args.runtime_manifest, 1 << 20, RUNTIME_SHA))
    require(runtime['completed'] is True and runtime['source_commit'] == runtime['compiled_source_commit'] == CORE,
            'fixed frozen runtime source mismatch')
    require(runtime['rustflags'] == '-C target-cpu=native'
            and 'pclmulqdq' in runtime['compiler_environment']['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
            and 'target-cpu=native' in runtime['compiler_environment']['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS'],
            'fixed runtime native compiler environment mismatch')
    require(len(runtime['libraries']) == 92, 'frozen library inventory mismatch')
    libraries, checked_libraries = {}, []
    for record in runtime['libraries']:
        checked = info(record['frozen'], record['sha256'])
        require(checked['bytes'] == record['bytes'], 'frozen library length mismatch')
        checked_libraries.append(dict(target=record['target'], **checked))
        if record['target'] in ALIASES.values():
            require(record['target'] not in libraries, 'ambiguous direct library target')
            libraries[record['target']] = Path(record['frozen']).resolve()
    require(set(libraries) == set(ALIASES.values()) and len({p.parent for p in libraries.values()}) == 1,
            'missing/split frozen direct dependencies')
    raw_inputs, extraction, expected_statement = public_inputs(args)
    for name, cap in LIMITS.items():
        require(len(raw_inputs[name]) <= cap, 'extracted public input exceeds driver policy')
    driver = Path(__file__).with_name('verify_guarded_message_batch.rs')
    source_files = dict(driver=info(driver), runner=info(__file__), shared_helper=helper_info)
    rustc = shutil.which('rustc')
    require(rustc is not None, 'rustc unavailable')
    output.mkdir(parents=True)
    inputs = output / 'public-inputs'
    inputs.mkdir()
    paths = {}
    for name, raw in raw_inputs.items():
        paths[name] = inputs / (name + ('.bin' if name == 'proof' else '.json'))
        paths[name].write_bytes(raw)
    executable = output / 'verify-guarded-message-batch'
    command = [rustc, '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
        '-C', 'codegen-units=1', str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    manifest = dict(schema_version=1, scope=__doc__, completed=False,
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        source_files=source_files, fixed_public_source=source_info, fixed_worker=worker_info,
        runtime_manifest=runtime_info, frozen_core_source=CORE, frozen_libraries=checked_libraries,
        expected_program_id=PROGRAM_ID, input_preparation=extraction,
        public_inputs={name: info(path) for name, path in paths.items()},
        workers=dict(native=4, rayon=4), address_space_cap_bytes=total_cap,
        controller_address_space_cap_bytes=reserve, child_address_space_cap_bytes=total_cap-reserve,
        driver_only_compilation=True, no_backend_rebuild=True, no_witness_frames=True,
        no_prover_invoked=True, native_crypto_verified=False, no_transaction_or_block_validation=True, runs=[])
    atomic_json(output / 'manifest.json', manifest)
    environment = dict(os.environ, RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4', CARGO_BUILD_JOBS='4')
    try:
        run(command, output / 'compile-driver.log', args.timeout_seconds, total_cap-reserve,
            environment, manifest, output, 'compile_driver')
        info(driver, source_files['driver']['sha256'])
        info(args.source, SOURCE_SHA)
        info(args.worker, WORKER_SHA)
        manifest['executable'] = info(executable)
        verify = [str(executable), str(args.source.resolve()), str(args.worker.resolve()),
                  *(str(paths[name]) for name in LIMITS), str(output / 'verified')]
        run(verify, output / 'verify.log', args.timeout_seconds, total_cap-reserve,
            environment, manifest, output, 'final_verify_and_altered_claim_rejection')
        result = json.loads((output / 'verified/verification.json').read_bytes())
        pending = sum(len(claim.get('native_receipts', [])) for claim in json.loads(raw_inputs['claims']))
        require(result['final_verifier_accepted'] is True and result['altered_claim_rejected'] is True
                and result['program_id'] == PROGRAM_ID and result['pending_native_checks'] == pending
                and result['native_crypto_verified'] is False, 'actual result differs from fixed guarded policy')
        for name in LIMITS:
            require(result['input_sha256'][name] == sha(raw_inputs[name]), 'driver input digest mismatch')
        for filename, label in [('verified-claims.json', 'verified_claims_sha256'),
                ('verified-statement.json', 'verified_statement_sha256'), ('canonical-counts.json', 'canonical_counts_sha256'),
                ('pending-native-receipts.json', 'pending_native_receipts_sha256')]:
            info(output / 'verified' / filename, result[label])
        require(json.loads((output / 'verified/canonical-counts.json').read_bytes()) == json.loads(raw_inputs['counts']),
                'verified public counts differ from supplied values')
        if expected_statement is not None:
            require(json.loads((output / 'verified/verified-claims.json').read_bytes()) == json.loads(raw_inputs['claims']),
                    'canonical pinned prefix claims differ after typed decoding')
            require(json.loads((output / 'verified/verified-statement.json').read_bytes()) == expected_statement,
                    'reconstructed statement differs from pinned diagnostic statement')
        manifest['result'] = result
        manifest['outputs'] = {path.name: info(path) for path in (output / 'verified').iterdir()}
        manifest['completed'] = True
        print(json.dumps(dict(completed=True, actual_final_verification=True, altered_claim_rejected=True,
            pending_native_checks=pending, native_crypto_verified=False, no_block_validation=True, output=str(output))), flush=True)
    except BaseException as error:
        manifest['failure'] = dict(type=type(error).__name__, message=str(error))
        raise
    finally:
        manifest.pop('active', None)
        manifest['all_started_children_reaped'] = True
        atomic_json(output / 'manifest.json', manifest)


if __name__ == '__main__':
    main()
