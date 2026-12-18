#!/usr/bin/env python3
"""Bounded verifier-only gate; fixed original RCS/Rs64 key, no prover or frames.

Pair mode extracts UNTRUSTED public inputs from the existing 0+2 artifacts.
Only the compiled driver's final Verifier::verify can accept the proof.
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts').resolve()
SOURCE_SHA = '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd'
RUNTIME_SHA = '91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48'
CORE = '40975fb1eab0be883f924073c25b926482462bd1'
PROGRAM_ID = 'Digest([151, 85, 170, 58, 61, 23, 63, 224, 225, 246, 112, 119, 214, 44, 111, 244, 228, 94, 137, 26, 4, 240, 78, 166, 227, 60, 180, 109, 231, 244, 152, 12])'
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel', 'serde_json': 'serde_json', 'sha2': 'sha2'}
PAIR_PINS = {
    'report.json': '641ae1e84eeaa74df9dd3b6155481346959ebc30b44dfcbf83880974374c0a23',
    'geometry.json': '2ad7c56f7dcdb2e54b4e6bb2afeb6d8db9f6ce4aa69ee1c05fc1d32abff45676',
    'header.json': '3c01104d5179fe400dd1d4b1d6e344e76ee30dc1256cba3e1958e8d147ee6cca',
    'proof.bin': '2bf672ac82efd55b43482a1fa72f65fe351897f2600643bb2e9977e9e1c75aa3',
    'statement.json': 'b4fca24114f9867e79dc3a9cb238b4997ed1f60db49f794754bea7642faa0003',
}
LIMITS = {'claims': 16 << 20, 'counts': 1 << 20, 'header': 16 << 20, 'proof': 64 << 20}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def info(path, expected=None):
    path = Path(path).resolve()
    with path.open('rb') as stream:
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    require(expected is None or digest == expected, f'hash mismatch: {path}')
    return dict(path=str(path), sha256=digest, bytes=path.stat().st_size)


def read(path, maximum, expected=None):
    with Path(path).open('rb') as stream:
        raw = stream.read(maximum + 1)
    require(len(raw) <= maximum, f'input byte limit exceeded: {path}')
    require(expected is None or sha(raw) == expected, f'input hash mismatch: {path}')
    return raw


def atomic_json(path, value):
    temporary = path.with_name(path.name + f'.{os.getpid()}.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n')
    temporary.replace(path)


def json_bytes(value):
    return (json.dumps(value, sort_keys=True, separators=(',', ':')) + '\n').encode()


class Cancelled(Exception):
    pass


def cancel(signum, _frame):
    raise Cancelled(f'cancelled by signal {signum}')


def reap(child):
    if child is None:
        return
    for signum in (signal.SIGTERM, signal.SIGKILL):
        if child.poll() is not None:
            child.wait()
            return
        try:
            os.killpg(child.pid, signum)
        except ProcessLookupError:
            pass
        try:
            child.wait(timeout=5)
            return
        except subprocess.TimeoutExpired:
            continue
    child.wait()


def child_setup(parent, address_space, old_mask):
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(1, signal.SIGTERM, 0, 0, 0) != 0:
        raise OSError(ctypes.get_errno(), 'PR_SET_PDEATHSIG failed')
    if os.getppid() != parent:
        os._exit(143)
    resource.setrlimit(resource.RLIMIT_AS, (address_space, address_space))
    signal.pthread_sigmask(signal.SIG_SETMASK, old_mask)


def run(command, log_path, timeout, child_cap, environment, manifest, output, phase):
    child = None
    started = time.monotonic()
    try:
        with log_path.open('wb') as log:
            mask = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGINT, signal.SIGTERM})
            try:
                parent = os.getpid()
                child = subprocess.Popen(command, cwd=ROOT, env=environment, stdout=log,
                    stderr=subprocess.STDOUT, start_new_session=True,
                    preexec_fn=lambda: child_setup(parent, child_cap, mask))
                manifest['active'] = dict(phase=phase, pid=child.pid, command=command)
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, mask)
            atomic_json(output / 'manifest.json', manifest)
            print(json.dumps(dict(event='started', phase=phase, pid=child.pid)), flush=True)
            while True:
                waited, status, usage = os.wait4(child.pid, os.WNOHANG)
                if waited:
                    child.returncode = os.waitstatus_to_exitcode(status)
                    record = dict(phase=phase, command=command, pid=child.pid,
                        returncode=child.returncode, peak_rss_kib=usage.ru_maxrss,
                        elapsed_seconds=time.monotonic() - started, reaped=True)
                    manifest['runs'].append(record)
                    manifest.pop('active', None)
                    atomic_json(output / 'manifest.json', manifest)
                    require(child.returncode == 0, f'{phase} failed; see {log_path}')
                    return
                require(time.monotonic() - started <= timeout, f'{phase} timeout')
                time.sleep(0.1)
    finally:
        # Cancellation is blocked only while terminating/waiting the attached
        # process group. No compiler/verifier may survive the controller.
        term = signal.signal(signal.SIGTERM, signal.SIG_IGN)
        interrupt = signal.signal(signal.SIGINT, signal.SIG_IGN)
        try:
            reap(child)
        finally:
            signal.signal(signal.SIGTERM, term)
            signal.signal(signal.SIGINT, interrupt)


def public_inputs(args):
    if args.pair_artifacts is None:
        require(all(getattr(args, name) is not None for name in LIMITS),
            'provide all --claims/--counts/--header/--proof, or --pair-artifacts')
        raw = {name: read(getattr(args, name), cap) for name, cap in LIMITS.items()}
        return raw, dict(mode='explicit_untrusted_public_inputs',
            files={name: info(getattr(args, name)) for name in LIMITS}), None
    require(all(getattr(args, name) is None for name in LIMITS),
        'pair extraction and explicit public inputs are mutually exclusive')
    base = args.pair_artifacts.resolve()
    raw = {name: read(base / name, 16 << 20, pin) for name, pin in PAIR_PINS.items()}
    report, geometry = (json.loads(raw[name]) for name in ('report.json', 'geometry.json'))
    require(report['transaction_indices'] == geometry['transaction_indices'] == [0, 2], 'pinned pair index directory')
    claims = report['independent_indexed_claims']
    separate = geometry['separate_source_geometries']
    require(len(claims) == len(separate) == 2, 'pinned pair claim/count rows')
    counts = []
    for component_table in separate:
        components = component_table['components']
        require(len(components) == 897 and [c['id'] for c in components] == list(range(897)),
            'original component count directory')
        row = [c['visits'] for c in components]
        require(all(type(n) is int and 0 <= n < 2**32 for n in row), 'public count integer range')
        counts.append(row)
    # Never consult report.accepted or use geometry/local checks as acceptance.
    prepared = dict(claims=json_bytes(claims), counts=json_bytes(counts),
        header=raw['header.json'], proof=raw['proof.bin'])
    metadata = dict(mode='pinned_pair_untrusted_public_input_extraction', transaction_indices=[0, 2],
        contiguous_prefix=False, omitted_transaction_indices=[1],
        files={name: info(base / name, pin) for name, pin in PAIR_PINS.items()},
        input_authority='None; the actual fixed-key final verifier decides acceptance')
    return prepared, metadata, json.loads(raw['statement.json'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--pair-artifacts', type=Path)
    for name in LIMITS:
        parser.add_argument('--' + name, type=Path)
    parser.add_argument('--source', type=Path, default=ARTIFACT_ROOT / 'journal-frontier/journal-frontier-circuits.json')
    parser.add_argument('--runtime-manifest', type=Path, default=ARTIFACT_ROOT / 'block-path/message-runtime-v1/runtime-manifest.json')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--timeout-seconds', type=int, default=180)
    args = parser.parse_args()
    require(1 <= args.timeout_seconds <= 600, 'bounded per-phase timeout is 1..600 seconds')
    for signum in (signal.SIGINT, signal.SIGTERM):
        signal.signal(signum, cancel)
    reserve, total_cap = 512 << 20, 24 << 30
    resource.setrlimit(resource.RLIMIT_AS, (reserve, total_cap))
    output = args.output.resolve()
    require(ARTIFACT_ROOT in output.parents and not output.exists(), 'fresh external HDD output required')
    source_info = info(args.source, SOURCE_SHA)
    runtime_info = info(args.runtime_manifest, RUNTIME_SHA)
    runtime = json.loads(read(args.runtime_manifest, 1 << 20, RUNTIME_SHA))
    require(runtime['completed'] is True and runtime['source_commit'] == runtime['compiled_source_commit'] == CORE,
        'fixed frozen runtime source mismatch')
    require(runtime['rustflags'] == '-C target-cpu=native'
        and 'pclmulqdq' in runtime['compiler_environment']['EVM_PROOF_CARGO_CFG_TARGET_FEATURE'].split(',')
        and 'target-cpu=native' in runtime['compiler_environment']['EVM_PROOF_CARGO_ENCODED_RUSTFLAGS'],
        'fixed runtime native compiler environment mismatch')
    require(len(runtime['libraries']) == 92, 'frozen library inventory mismatch')
    libraries, library_info = {}, []
    for record in runtime['libraries']:
        checked = info(record['frozen'], record['sha256'])
        require(checked['bytes'] == record['bytes'], 'frozen library length mismatch')
        library_info.append(dict(target=record['target'], **checked))
        if record['target'] in ALIASES.values():
            require(record['target'] not in libraries, 'ambiguous direct library target')
            libraries[record['target']] = Path(record['frozen']).resolve()
    require(set(libraries) == set(ALIASES.values()) and len({p.parent for p in libraries.values()}) == 1,
        'missing/split frozen direct dependencies')
    raw_inputs, input_metadata, pair_statement = public_inputs(args)
    for name, cap in LIMITS.items():
        require(len(raw_inputs[name]) <= cap, 'extracted public input exceeds driver policy')
    driver = Path(__file__).with_name('verify_message_batch.rs')
    source_files = dict(driver=info(driver), runner=info(__file__))
    rustc = shutil.which('rustc')
    require(rustc is not None, 'rustc unavailable')
    output.mkdir(parents=True)
    inputs = output / 'public-inputs'
    inputs.mkdir()
    paths = {}
    for name, raw in raw_inputs.items():
        paths[name] = inputs / (name + ('.bin' if name == 'proof' else '.json'))
        paths[name].write_bytes(raw)
    executable = output / 'verify-message-batch'
    command = [rustc, '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
        '-C', 'codegen-units=1', str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    manifest = dict(schema_version=1, scope=__doc__, completed=False,
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        source_files=source_files, fixed_public_source=source_info, runtime_manifest=runtime_info,
        frozen_core_source=CORE, frozen_libraries=library_info, expected_program_id=PROGRAM_ID,
        input_preparation=input_metadata, public_inputs={name: info(path) for name, path in paths.items()},
        workers=dict(native=4, rayon=4), address_space_cap_bytes=total_cap,
        controller_address_space_cap_bytes=reserve, child_address_space_cap_bytes=total_cap-reserve,
        driver_only_compilation=True, no_backend_rebuild=True, no_witness_frames=True,
        no_prover_invoked=True, no_transaction_or_block_validation=True, runs=[])
    atomic_json(output / 'manifest.json', manifest)
    environment = dict(os.environ, RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4', CARGO_BUILD_JOBS='4')
    try:
        run(command, output / 'compile-driver.log', args.timeout_seconds, total_cap-reserve,
            environment, manifest, output, 'compile_driver')
        # Detect edited source inputs before the verifier process is started.
        info(driver, source_files['driver']['sha256'])
        info(args.source, SOURCE_SHA)
        manifest['executable'] = info(executable)
        verify = [str(executable), str(args.source.resolve()), *(str(paths[name]) for name in LIMITS), str(output / 'verified')]
        run(verify, output / 'verify.log', args.timeout_seconds, total_cap-reserve,
            environment, manifest, output, 'final_verify_and_altered_claim_rejection')
        result = json.loads((output / 'verified/verification.json').read_bytes())
        require(result['final_verifier_accepted'] is True and result['altered_claim_rejected'] is True
            and result['program_id'] == PROGRAM_ID and result['pending_native_checks'] == 0,
            'actual driver result does not match fixed policy')
        for name in LIMITS:
            require(result['input_sha256'][name] == sha(raw_inputs[name]), 'driver input digest mismatch')
        for filename, label in [('verified-claims.json', 'verified_claims_sha256'),
                ('verified-statement.json', 'verified_statement_sha256'), ('canonical-counts.json', 'canonical_counts_sha256')]:
            info(output / 'verified' / filename, result[label])
        require(json.loads((output / 'verified/canonical-counts.json').read_bytes()) == json.loads(raw_inputs['counts']),
            'typed verified public counts differ from supplied public values')
        if pair_statement is not None:
            require(json.loads((output / 'verified/verified-claims.json').read_bytes()) == json.loads(raw_inputs['claims']),
                'canonical pinned pair claims differ after typed decoding')
            require(json.loads((output / 'verified/verified-statement.json').read_bytes()) == pair_statement,
                'reconstructed pair statement differs from original diagnostic statement')
        manifest['result'] = result
        manifest['outputs'] = {path.name: info(path) for path in (output / 'verified').iterdir()}
        manifest['completed'] = True
        print(json.dumps(dict(completed=True, actual_final_verification=True,
            altered_claim_rejected=True, no_block_validation=True, output=str(output))), flush=True)
    except BaseException as error:
        manifest['failure'] = dict(type=type(error).__name__, message=str(error))
        raise
    finally:
        manifest.pop('active', None)
        manifest['all_started_children_reaped'] = True
        atomic_json(output / 'manifest.json', manifest)


if __name__ == '__main__':
    main()
