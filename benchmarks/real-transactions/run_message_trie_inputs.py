#!/usr/bin/env python3
"""Serial bounded preparation of all 30 pinned historical provider-input files.

Calls the existing strict indexed extractor unchanged. No EVM re-execution,
circuit WG, RCS/prover library loading, proof, Osaka validation or occupancy claim.
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
import time

ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts').resolve()
BUNDLE_SHA = '93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad'
FACTS_SHA = 'ce5aa71682aa29c1e5ab4f8499bb4175d7d60d9c46c288f7d76122db950df407'
PHASES_SHA = '28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d'
RUNTIME_SHA = '91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48'
PUBLIC_SOURCE_SHA = '7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd'
SOURCE_PINS = {
    'message_trie_inputs.py': 'b8d7c515f6d2e9fb2c3f054badd4f6666a8fe162dd505fa808bc2079df2b81c6',
    'message-input-pins.json': '295d4fd0caf67ac0645daae27304a51330edc9b69ebf415a4b7e7f843ab6b3bc',
    'tx0_trie_inputs.py': 'cf27444d6ea20e4da01949c67f00d9541c50f204210fa0e17297752e354aa72b',
    'audit_block_input.py': '0646d210cc9a1b217117bb4da6d3cb7972d7456168fa75ebdae8352674410ffd',
    'eth_encoding.py': '4063f0b818d6bb61ff6f491e45ddc55c5f51a9cb281d5b25e8c89196d3760166',
    'derive_message_boundaries.py': '6a9be244f48d446187f5df5bcd700d1a9b62eaa947e97e8d3fbb284b8ca30c47',
    'reconstruct_state_root.py': 'c67ce7455922e6b9f87d16d65a22f67eb0ba0725e93a675c01d68344d7f4f68c',
    'reconstruct_prefix_roots.py': '1bf2b8046396dfdae9264a7b43414130b317b927e400f168c6fc5c8993205f6e',
    '../word-chiplets/sha3-replay/make-fixtures.py': '3fa91198adf39e2711447c9638ae0e761da32b4144b5d8abbac9b32aa646e00c',
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def file_info(path, expected=None):
    path = path.resolve()
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(chunk)
    actual = digest.hexdigest()
    require(expected is None or actual == expected, f'hash mismatch: {path}')
    return dict(path=str(path), sha256=actual, bytes=path.stat().st_size)


def write_json(path, value):
    temporary = path.with_name(path.name + f'.{os.getpid()}.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n')
    temporary.replace(path)


class Cancelled(Exception):
    def __init__(self, signum):
        self.signum = signum
        super().__init__(f'cancelled by signal {signum}')


def cancel(signum, _frame):
    raise Cancelled(signum)


def reap(process):
    """All extraction children are attached, single, and killed as one group."""
    if process is None:
        return
    for signum, timeout in ((signal.SIGTERM, 5), (signal.SIGKILL, 5)):
        if process.poll() is not None:
            process.wait()
            return
        try:
            os.killpg(process.pid, signum)
        except ProcessLookupError:
            pass
        try:
            process.wait(timeout=timeout)
            return
        except subprocess.TimeoutExpired:
            continue
    # Do not leave an unreaped child to continue after a timeout/cancellation.
    process.wait()


def child_setup(parent_pid, address_space, signal_mask):
    # Linux parent-death protection also covers a killed controller. The normal
    # SIGINT/SIGTERM path below still terminates/waits the whole process group.
    libc = ctypes.CDLL(None, use_errno=True)
    if libc.prctl(1, signal.SIGTERM, 0, 0, 0) != 0:
        raise OSError(ctypes.get_errno(), 'PR_SET_PDEATHSIG failed')
    if os.getppid() != parent_pid:
        os._exit(143)
    resource.setrlimit(resource.RLIMIT_AS, (address_space, address_space))
    signal.pthread_sigmask(signal.SIG_SETMASK, signal_mask)


def check_output(directory, index, pin, phase, expected_inputs):
    manifest_path = directory / 'manifest.json'
    manifest = json.loads(manifest_path.read_bytes())
    filename = f'message-trie-inputs-{index:02}.json'
    require(manifest['schema_version'] == 2 and manifest['transaction_index'] == index
        and manifest['transaction_hash'] == pin['transaction_hash'] and manifest['output_file'] == filename
        and manifest['checked_prior_deltas'] == index and manifest['no_evm_reexecution'] is True
        and manifest['no_standalone_proof_authority'] is True, 'child manifest identity/scope mismatch')
    data_info = file_info(directory / filename, manifest['output_sha256'])
    require(data_info['bytes'] == manifest['output_bytes'], 'child output byte count mismatch')
    data = json.loads((directory / filename).read_bytes())
    roots = dict(before_transaction=phase['before_root'], prepared_message=phase['prepared_root'],
        message_result=phase['message_root'], settled_transaction=phase['settled_root'])
    require(data['schema_version'] == 2 and data['transaction_index'] == index
        and data['transaction_hash'] == pin['transaction_hash'] and data['bundle_sha256'] == BUNDLE_SHA
        and data['fork'] == 'Shanghai' and data['roots'] == roots == manifest['roots']
        and data['candidate_message'] == phase['candidate_message'], 'child data roots/public claim mismatch')
    require(data['provenance'] == manifest['inputs'] and set(manifest['inputs']) == set(expected_inputs),
        'child input provenance key mismatch')
    for label, info in expected_inputs.items():
        require(manifest['inputs'][label] == info, f'child input provenance mismatch: {label}')
    require(set(data['helper_sha256']) == {name for name in SOURCE_PINS if not name.startswith('../')},
        'child helper source coverage mismatch')
    for name, actual in data['helper_sha256'].items():
        require(name in SOURCE_PINS and actual == SOURCE_PINS[name], 'child helper source mismatch')
    require(len(data['root_derivation']['checked_prior_deltas']) == index, 'child prefix-check extent mismatch')
    return dict(transaction_index=index, transaction_hash=pin['transaction_hash'], roots=roots,
        manifest=file_info(manifest_path), data=data_info, accounts=manifest['accounts'],
        storage_slots=manifest['storage_slots'], nonempty_code_images=manifest['nonempty_code_images'],
        path_preimages=manifest['path_preimages'], checked_prior_deltas=index)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('bundle', 'facts', 'phases', 'deltas-dir', 'resources-dir', 'traces-dir', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--memory-gib', type=int, default=24)
    parser.add_argument('--timeout-seconds', type=int, default=180)
    parser.add_argument('--batch-timeout-seconds', type=int, default=7200)
    parser.add_argument('--runtime-manifest', type=Path,
        default=ARTIFACT_ROOT / 'block-path/message-runtime-v1/runtime-manifest.json')
    parser.add_argument('--public-source', type=Path,
        default=ARTIFACT_ROOT / 'journal-frontier/journal-frontier-circuits.json')
    args = parser.parse_args()
    require(1 <= args.memory_gib <= 24 and 1 <= args.timeout_seconds <= 900
        and 1 <= args.batch_timeout_seconds <= 7200, 'resource/time cap outside bounded controller profile')
    total_cap, controller_reserve = args.memory_gib * 2**30, 256 * 2**20
    # Parent soft limit + one child's hard limit together stay within the cap.
    resource.setrlimit(resource.RLIMIT_AS, (controller_reserve, total_cap))
    for signum in (signal.SIGINT, signal.SIGTERM):
        signal.signal(signum, cancel)
    source = Path(__file__).resolve().parent
    project = source.parents[1]
    output = args.output.resolve()
    require(ARTIFACT_ROOT in output.parents and not output.exists(), 'fresh external HDD output required')
    source_files = {name: file_info(source / name, expected) for name, expected in SOURCE_PINS.items()}
    controller_info = file_info(Path(__file__))
    pins = json.loads((source / 'message-input-pins.json').read_bytes())
    require(pins['schema_version'] == 1 and pins['bundle_sha256'] == BUNDLE_SHA
        and pins['phases_sha256'] == PHASES_SHA and len(pins['transactions']) == 30, 'pin manifest domain')
    block_inputs = {name: file_info(getattr(args, name), expected)
        for name, expected in [('bundle', BUNDLE_SHA), ('facts', FACTS_SHA), ('phases', PHASES_SHA)]}
    phases = json.loads(args.phases.read_bytes())
    require(len(phases['transactions']) == len(phases['inputs']) == 30, 'phase directory coverage')
    selected = []
    for index, pin in enumerate(pins['transactions']):
        phase, phase_inputs = phases['transactions'][index], phases['inputs'][index]
        require(pin['transaction_index'] == phase['index'] == phase_inputs['index'] == index
            and pin['transaction_hash'] == phase['transaction_hash']
            and pin['delta_sha256'] == phase_inputs['delta_sha256'], 'ordered selected input identity')
        selected.append(dict(
            delta=file_info(args.deltas_dir / f'state-delta-{index:02}.json', pin['delta_sha256']),
            resources=file_info(args.resources_dir / f'resource-advice-{index:02}.json', pin['resource_sha256']),
            trace=file_info(args.traces_dir / f'transaction-{index:02}.json', pin['trace_sha256'])))
    metadata = dict(runtime_manifest=file_info(args.runtime_manifest, RUNTIME_SHA),
        expected_core_source='40975fb1eab0be883f924073c25b926482462bd1',
        public_rcs_source=file_info(args.public_source, PUBLIC_SOURCE_SHA),
        scope='Hash-pinned provenance metadata only; no RCS/prover library is loaded or compiled')
    identity = dict(source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=project, text=True).strip(),
        controller=controller_info, source_files=source_files,
        python=dict(version=sys.version, executable=file_info(Path(sys.executable))), metadata=metadata)
    output.mkdir(parents=True)
    (output / 'logs').mkdir()
    write_json(output / 'batch-inputs.json', dict(schema_version=1, identity=identity,
        pin_manifest=source_files['message-input-pins.json'], block_inputs=block_inputs, selected=selected))
    report = dict(schema_version=1, scope='Historical Shanghai state-provider data only; no Osaka/block proof or occupancy claim',
        identity=identity, memory_cap_bytes=total_cap, child_address_space_cap_bytes=total_cap - controller_reserve,
        worker_environment_limit=4, concurrent_children=1, completed=[], status='running')
    process = None
    deadline = time.monotonic() + args.batch_timeout_seconds
    try:
        for index, pin in enumerate(pins['transactions']):
            for name, expected in SOURCE_PINS.items():
                file_info(source / name, expected)
            child_output = output / f'transaction-{index:02}'
            command = [sys.executable, str(source / 'message_trie_inputs.py'), '--transaction-index', str(index),
                '--bundle', block_inputs['bundle']['path'], '--facts', block_inputs['facts']['path'],
                '--phases', block_inputs['phases']['path'], '--prefix-deltas-dir', str(args.deltas_dir.resolve()),
                '--delta', selected[index]['delta']['path'], '--resources', selected[index]['resources']['path'],
                '--trace', selected[index]['trace']['path'], '--output', str(child_output)]
            environment = dict(os.environ, PYTHONDONTWRITEBYTECODE='1', RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4')
            parent_pid = os.getpid()
            with (output / 'logs' / f'{index:02}.stdout.log').open('wb') as stdout, \
                    (output / 'logs' / f'{index:02}.stderr.log').open('wb') as stderr:
                # Do not allow cancellation between child creation and storing
                # its handle. Restore the inherited mask in the child as well.
                blocked = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGINT, signal.SIGTERM})
                try:
                    process = subprocess.Popen(command, cwd=project, env=environment, stdout=stdout, stderr=stderr,
                        start_new_session=True,
                        preexec_fn=lambda: child_setup(parent_pid, total_cap - controller_reserve, blocked))
                    report['active'] = dict(transaction_index=index, pid=process.pid, command=command)
                finally:
                    signal.pthread_sigmask(signal.SIG_SETMASK, blocked)
                write_json(output / 'batch-report.json', report)
                print(json.dumps(dict(event='started', transaction_index=index, pid=process.pid)), flush=True)
                child_deadline = min(deadline, time.monotonic() + args.timeout_seconds)
                while process.poll() is None:
                    remaining = child_deadline - time.monotonic()
                    if remaining <= 0:
                        raise TimeoutError(f'transaction {index} exceeded its bounded deadline')
                    try:
                        process.wait(timeout=min(5, remaining))
                    except subprocess.TimeoutExpired:
                        pass
                require(process.wait() == 0, f'transaction {index} extraction failed; preserve logs and stop')
            process = None
            expected_inputs = dict(pins=source_files['message-input-pins.json'], **block_inputs, **selected[index])
            expected_inputs.update({f'prefix_delta_{prior:02}': selected[prior]['delta'] for prior in range(index)})
            item = check_output(child_output, index, pin, phases['transactions'][index], expected_inputs)
            for name, expected in SOURCE_PINS.items():
                file_info(source / name, expected)
            report['completed'].append(item)
            report.pop('active', None)
            write_json(output / 'batch-report.json', report)
            print(json.dumps(dict(event='completed', transaction_index=index, data_sha256=item['data']['sha256'])), flush=True)
        report.update(status='passed', all_children_reaped=True, messages=30,
            total_accounts=sum(item['accounts'] for item in report['completed']),
            total_storage_slots=sum(item['storage_slots'] for item in report['completed']))
        write_json(output / 'batch-report.json', report)
        print(json.dumps(dict(event='passed', messages=30, output=str(output))), flush=True)
        return 0
    except BaseException as error:
        # Ignore repeated cancellation only during mandatory terminate/wait.
        for signum in (signal.SIGINT, signal.SIGTERM):
            signal.signal(signum, signal.SIG_IGN)
        reap(process)
        report.update(status='cancelled' if isinstance(error, (Cancelled, KeyboardInterrupt)) else 'failed',
            error=repr(error), all_children_reaped=True)
        write_json(output / 'batch-report.json', report)
        print(json.dumps(dict(event=report['status'], error=repr(error), output=str(output))), file=sys.stderr, flush=True)
        return 128 + error.signum if isinstance(error, Cancelled) else 130 if isinstance(error, KeyboardInterrupt) else 1


if __name__ == '__main__':
    sys.exit(main())
