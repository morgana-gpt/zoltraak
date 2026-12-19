#!/usr/bin/env python3
"""Serial4/24-worker benchmark of the SAME complete genuine admitted-message witnesses.

This fixed b97/c56/key177 overlap experiment does not enable a fork, authenticate
transaction admission/fees, or check native recovery. Unsupported source domains
must still fail. Block data identity is a byte inventory, not block acceptance.
"""
import argparse
import ctypes
import json
import os
from pathlib import Path
import resource
import signal
import statistics
import subprocess
import sys
import time

import block_input_identity as identity
import message_prefix_run as common

ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts')
MAX_METADATA_BYTES = 256 << 20
WORKER_MODES = (4, 24)
PARENT_CAP = 256 << 20
TOTAL_CAP = 24 << 30
EXTRA_TARGETS = ('libc', 'rayon', 'tracing')


def save(path, value):
    temporary = path.with_suffix(path.suffix + '.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n')
    os.replace(temporary, path)


def run_bounded(command, log, timeout, workers, started):
    """One attached serial process group, with exact thread env and reap on all exits."""
    common.require(workers in WORKER_MODES, 'Only4/24-worker modes are reviewed')
    parent, child = os.getpid(), None
    env = dict(os.environ, RAYON_NUM_THREADS=str(workers), OMP_NUM_THREADS=str(workers),
        OMP_THREAD_LIMIT=str(workers), OMP_DYNAMIC='FALSE')
    def limits():
        resource.setrlimit(resource.RLIMIT_AS, (TOTAL_CAP - PARENT_CAP, TOTAL_CAP - PARENT_CAP))
        libc = ctypes.CDLL(None, use_errno=True)
        if libc.prctl(1, signal.SIGKILL, 0, 0, 0) != 0 or os.getppid() != parent:
            os._exit(125)
    try:
        blocked = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
        try:
            def setup():
                limits()
                signal.pthread_sigmask(signal.SIG_SETMASK, blocked)
            child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                env=env, start_new_session=True, preexec_fn=setup)
        finally:
            signal.pthread_sigmask(signal.SIG_SETMASK, blocked)
        started(child.pid)
        deadline = time.monotonic() + timeout
        while True:
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            if pid:
                child.returncode = os.waitstatus_to_exitcode(status)
                return child.returncode, usage.ru_maxrss
            if time.monotonic() >= deadline:
                raise TimeoutError(f'Attached child exceeded {timeout}s: {command[0]}')
            time.sleep(0.05)
    finally:
        if child is not None:
            previous = {sig: signal.signal(sig, signal.SIG_IGN)
                for sig in (signal.SIGTERM, signal.SIGINT)}
            try:
                for sig in (signal.SIGTERM, signal.SIGKILL):
                    try:
                        os.killpg(child.pid, sig)
                    except ProcessLookupError:
                        pass
                    if child.returncode is None:
                        try:
                            child.wait(timeout=5)
                        except subprocess.TimeoutExpired:
                            pass
                child.wait()
            finally:
                for sig, handler in previous.items():
                    signal.signal(sig, handler)


def check_report(report, workers, messages, root_process_cpu=False):
    common.require(report['accepted'] is True and report['messages'] == messages
        and report['workers'] == workers and report['source_components'] == 898
        and report['bridge_components'] == 912 and report['one_entry_count'] == 1
        and report['native_crypto_checked'] is False
        and report['pending_native_checks'] == report['native_receipts']
        and report['worker_environment'] == dict(native=workers, rayon=workers, OMP_NUM_THREADS=str(workers), OMP_DYNAMIC='FALSE'),
        'Actual aggregate report/worker/scope differs')
    samples = report['untraced_samples']
    common.require(len(samples) == 4 and all(sample['accepted'] is True
        and sample['traced'] is False and sample['warmup'] is (index == 0)
        and sample['repetition'] == index for index, sample in enumerate(samples)),
        'One warmup+three untraced primary samples required')
    diagnostic = report['diagnostic']
    common.require(diagnostic['excluded_from_primary'] is True
        and diagnostic['accepted'] is True and diagnostic['proof_bytes_exact'] is True
        and diagnostic['header_exact'] is True, 'Separate diagnostic changed the actual stream')
    common.require(all(sample['proof_sha256'] == report['proof_sha256']
        and sample['proof_bytes'] == report['proof_bytes'] for sample in samples),
        'Samples did not preserve the exact proof stream')
    for row in [*samples, diagnostic]:
        for name in ('pack', 'prove', 'producer', 'verify'):
            wall = {'pack': 'pack_ms', 'prove': 'prove_after_pack_ms',
                'producer': 'complete_producer_ms', 'verify': 'verify_ms'}[name]
            common.require(row[wall] > 0 and row[f'{name}_process_cpu_ms'] >= 0,
                'Missing real process CPU/wall measurements')
    common.require(report['changed_last_public_summary_rejected'] is True
        and report['changed_native_output_rejected'] is (True if report['native_receipts'] else None),
        'Actual public statement rejection control differs')

    if root_process_cpu:
        cpu = diagnostic['root_process_cpu']
        common.require(cpu['nonoverlapping_roots_only'] is True and cpu['nested_cpu_summed'] is False
            and cpu['root_process_cpu_sum_ms'] >= 0 and cpu['unspanned_process_cpu_ms'] >= -1e-6,
            'Invalid root process CPU accounting')
        wall_roots = {tuple(row['path']): row for row in diagnostic['budget']['all_nonoverlapping_roots']}
        common.require({tuple(row['path']) for row in cpu['roots']} == set(wall_roots),
            'Root CPU/wall inventories differ')
        for row in cpu['roots']:
            wall = wall_roots[tuple(row['path'])]
            common.require(len(row['path']) == 1 and row['calls'] == wall['calls']
                and row['inclusive_wall_ms'] == wall['inclusive_ms']
                and row['process_cpu_ms'] >= 0 and row['average_busy_cores'] >= 0,
                'Root process CPU/wall stage identity differs')


def comparison(reports):
    result = {}
    for phase, wall, cpu in (
            ('pack', 'pack_ms', 'pack_process_cpu_ms'),
            ('prove_after_pack', 'prove_after_pack_ms', 'prove_process_cpu_ms'),
            ('complete_producer', 'complete_producer_ms', 'producer_process_cpu_ms'),
            ('verify', 'verify_ms', 'verify_process_cpu_ms')):
        modes = {}
        for workers in WORKER_MODES:
            samples = reports[workers]['untraced_samples'][1:]
            modes[str(workers)] = dict(wall_ms=statistics.median(row[wall] for row in samples),
                process_cpu_ms=statistics.median(row[cpu] for row in samples),
                observed_average_cores=statistics.median(row[cpu] / row[wall] for row in samples))
        speedup = modes['4']['wall_ms'] / modes['24']['wall_ms']
        result[phase] = dict(modes=modes, wall_speedup_4_over_24=speedup,
            relative_efficiency=speedup / 6,
            process_cpu_ratio_24_over_4=(modes['24']['process_cpu_ms'] / modes['4']['process_cpu_ms']
                if modes['4']['process_cpu_ms'] else None))
    return dict(stages=result, sample_order=[4, 24],
        scope='Descriptive same-witness proof scaling only; fixed order/cache/host effects are not randomized',
        independent_medians_are_not_additive=True, diagnostic_excluded=True,
        setup_or_witness_generation_included=False, full_block_forecast=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('runtime-manifest', 'base', 'guarded', 'worker', 'guard-manifest',
                 'target', 'bundle', 'phases', 'witness-batch-manifest', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    for name in ('target-sha256', 'phases-sha256', 'witness-batch-manifest-sha256'):
        parser.add_argument('--' + name, required=True)
    parser.add_argument('--root-process-cpu', action='store_true',
        help='Opt in only for the separate diagnostic: nonoverlapping root process CPU+wall')
    parser.add_argument('--compile-timeout-seconds', type=int, default=900)
    parser.add_argument('--proof-timeout-seconds', type=int, default=7200)
    args = parser.parse_args()
    for signum in (signal.SIGTERM, signal.SIGINT):
        signal.signal(signum, common.interrupted)
    common.require(1 <= args.compile_timeout_seconds <= 1800
        and 1 <= args.proof_timeout_seconds <= 14400, 'Bounded compile/proof deadline required')
    output = args.output.resolve()
    common.require(ARTIFACT_ROOT in output.parents and not output.exists(), 'Fresh external HDD output required')
    target, target_pin = identity.read_pinned_json(args.target, args.target_sha256, identity.MAX_TARGET_BYTES)
    identity.checked_target(target)
    bundle, bundle_pin = identity.read_pinned_json(args.bundle, target['bundle_sha256'], identity.MAX_BUNDLE_BYTES)
    inventory = identity.from_bundle(bundle, target)
    inventory.update(target_input=target_pin, bundle_input=bundle_pin,
        identity_module_sha256=common.digest(Path(identity.__file__)))
    del bundle
    messages = target['transaction_count']
    common.require(messages > 0, 'The existing admitted-message aggregate requires a nonempty inventory')
    phases, phase_pin = identity.read_pinned_json(args.phases, args.phases_sha256, MAX_METADATA_BYTES)
    batch, batch_pin = identity.read_pinned_json(args.witness_batch_manifest,
        args.witness_batch_manifest_sha256, MAX_METADATA_BYTES)
    common.require(phases['schema_version'] == 1 and phases['bundle_sha256'] == bundle_pin['sha256']
        and len(phases['transactions']) == messages, 'Independent ordered phase directory differs')
    common.require(batch['schema_version'] == 1 and batch['status'] == 'passed'
        and batch['all_children_reaped'] is True and batch['messages'] == messages
        and len(batch['completed']) == len(batch['selected_inputs']) == messages,
        'Require a complete actual witness inventory before proof production')
    common.require_fixed_runtime_scope(batch['source']['sha256'],
        batch['appended_worker']['sha256'], batch['guard_manifest']['sha256'])
    inputs = dict(target=target_pin, bundle=bundle_pin, phases=phase_pin, witness_batch_manifest=batch_pin)
    for name, path, expected in (('base', args.base, common.RESOLVER_SHA),
            ('guarded', args.guarded, common.GUARDED_SHA), ('worker', args.worker, common.WORKER_SHA),
            ('guard_manifest', args.guard_manifest, common.GUARD_MANIFEST_SHA)):
        inputs[name] = common.pin(path, expected)
    origins, artifact_pins, witness_inputs, producer_records = {}, {}, [], []
    batch_origin = dict(runtime_manifest=batch['runtime_manifest'], core_source=batch['core_source'])
    for index, (item, selected, transaction, phase) in enumerate(zip(batch['completed'],
            batch['selected_inputs'], inventory['transactions'], phases['transactions'])):
        common.require(item['transaction_index'] == selected['index'] == transaction['index'] == phase['index'] == index
            and item['transaction_hash'] == selected['transaction_hash'] == transaction['transaction_hash'] == phase['transaction_hash'],
            'Actual WG/data/independent phase order differs')
        common.require(selected['inputs']['bundle']['sha256'] == bundle_pin['sha256']
            and selected['inputs']['phases']['sha256'] == phase_pin['sha256'],
            'WG producer selected a different bundle/phase artifact')
        for info in [*selected['inputs'].values(), selected['input_manifest'], selected['trie_inputs']]:
            artifact_pins[(info['path'], info['sha256'])] = common.pin(info['path'], info['sha256'])
        producer_records.append({key: item[key] for key in (
            'transaction_index', 'transaction_hash', 'producer_runtime',
            'producer_source_commit', 'producer_executable_sha256', 'checkpoint_manifest') if key in item})
        info = item['outputs']['message-witness.json']
        witness_inputs.append(common.pin(info['path'], info['sha256']))
        origin = item.get('producer_runtime', batch_origin)
        key = (origin['runtime_manifest']['sha256'], origin['core_source'])
        if key not in origins:
            origins[key] = common.checked_runtime_origin(origin)
        else:
            common.pin(origin['runtime_manifest']['path'], key[0])
    del phases
    runtime, libraries = common.checked_runtime(args.runtime_manifest)
    extras = {}
    for target_name in EXTRA_TARGETS:
        records = [record for record in runtime['libraries'] if record['target'] == target_name]
        common.require(len(records) == 1, f'Unique frozen {target_name} library required')
        extras[target_name] = common.pin(records[0]['frozen'], records[0]['sha256'])
    driver = common.ROOT / 'benchmarks/real-transactions/message_aggregate_scaling.rs'
    paths = (driver, Path(__file__), Path(identity.__file__), Path(common.__file__),
        common.ROOT / 'benchmarks/real-transactions/message_batch_metrics.rs',
        common.ROOT / 'benchmarks/common-layer-profile/support/profile.rs',
        common.ROOT / 'benchmarks/real-transactions/tx29_message_run.py')
    source_files = {str(path.relative_to(common.ROOT)): common.digest(path) for path in paths}
    output.mkdir(parents=True)
    save(output / 'identity.json', inventory)
    request = dict(schema_version=1, inputs=inputs, identity=inventory)
    save(output / 'request.json', request)
    request_pin = common.pin(output / 'request.json')
    executable = output / 'actual-message-aggregate-scaling'
    compiler = common.pin(runtime['compiler_binary']['path'], runtime['compiler_binary']['sha256'])
    command = [compiler['path'], '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
        str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target_name in common.ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target_name]}']
    for alias, info in extras.items():
        command += ['--extern', f"{alias}={info['path']}"]
    if args.root_process_cpu:
        command += ['--cfg', 'feature="root-process-cpu"']
    commands = [('compile_driver', command, args.compile_timeout_seconds, 4)]
    for workers in WORKER_MODES:
        commands.append((f'workers_{workers}', [str(executable),
            *(['--root-process-cpu'] if args.root_process_cpu else []), str(workers),
            request_pin['path'], request_pin['sha256'], str(output / f'workers-{workers}')],
            args.proof_timeout_seconds, workers))
    manifest = dict(schema_version=1, scope=__doc__, completed=False, all_children_reaped=False,
        source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=common.ROOT, text=True).strip(),
        source_files=source_files, inputs=inputs, identity=inventory, request=request_pin,
        runtime_manifest=common.pin(args.runtime_manifest), core_source=runtime['compiled_source_commit'],
        runtime_policy=common.runtime_identity(common.digest(args.runtime_manifest)),
        retained_producer_runtimes=list(origins.values()), retained_producer_records=producer_records,
        libraries=runtime['libraries'],
        extra_libraries=extras, witness_inputs=witness_inputs, producer_inputs=list(artifact_pins.values()),
        compiler_environment=runtime['compiler_environment'], compiler_binary=compiler,
        commands={phase: cmd for phase, cmd, _, _ in commands}, worker_modes=list(WORKER_MODES),
        worker_environment=['native parallel::set_num_threads(argument)', 'RAYON_NUM_THREADS', 'OMP_NUM_THREADS', 'OMP_THREAD_LIMIT', 'OMP_DYNAMIC=FALSE'],
        process_cpu_clock='CLOCK_PROCESS_CPUTIME_ID', available_cpu_affinity=sorted(os.sched_getaffinity(0)),
        sample_plan=dict(per_mode=dict(warmup=1, measured_untraced=3, separate_diagnostic=1),
            separate_processes=True, serial_modes=list(WORKER_MODES)),
        total_address_space_cap_bytes=TOTAL_CAP, parent_address_space_cap_bytes=PARENT_CAP,
        child_address_space_cap_bytes=TOTAL_CAP-PARENT_CAP,
        no_backend_rebuild=True, source_frames_regenerated=False, trace_regathered=False,
        witness_generation_measured_here=False, transaction_admission_proved=False,
        preparation_and_fee_transitions_proved=False, full_block_validity=False,
        execution_fork_compatibility_established=False, independent_native_crypto_checked=False,
        runs=[])
    if args.root_process_cpu:
        manifest['root_process_cpu'] = dict(enabled=True, diagnostic_only=True, nested_cpu_summed=False,
            scope='Process CPU includes spinning/all pools; not useful-work utilization')
    save(output / 'manifest.json', manifest)
    resource.setrlimit(resource.RLIMIT_AS, (PARENT_CAP, TOTAL_CAP))
    reports = {}
    try:
        for phase, command, timeout, workers in commands:
            for relative, expected in source_files.items():
                common.pin(common.ROOT / relative, expected)
            for info in [*inputs.values(), request_pin, *witness_inputs, *artifact_pins.values()]:
                common.pin(info['path'], info['sha256'])
            common.pin(compiler['path'], compiler['sha256'])
            if executable.exists():
                common.pin(executable, manifest['executable_sha256'])
            def started(pid):
                manifest['active'] = dict(phase=phase, pid=pid, workers=workers)
                save(output / 'manifest.json', manifest)
                print(json.dumps(dict(event='started', phase=phase, pid=pid, workers=workers)), flush=True)
            with (output / f'{phase}.log').open('w') as log:
                status, rss = run_bounded(command, log, timeout, workers, started)
            active = manifest.pop('active')
            manifest['runs'].append(dict(phase=phase, workers=workers, pid=active['pid'],
                returncode=status, peak_rss_kib=rss, reaped=True))
            if executable.exists():
                manifest['executable_sha256'] = common.digest(executable)
            save(output / 'manifest.json', manifest)
            common.require(status == 0, f'{phase} failed; preserve partial output and stop')
            if phase.startswith('workers_'):
                mode = output / f'workers-{workers}'
                report = json.loads((mode / 'report.json').read_bytes())
                check_report(report, workers, messages, args.root_process_cpu)
                common.pin(mode / 'proof.bin', report['proof_sha256'])
                reports[workers] = report
                if workers == 24:
                    for name in ('proof.bin', 'header.json', 'statement.json', 'claims.json',
                            'native-receipts.json', 'geometry.json', 'occupancy.json', 'components.csv',
                            'aggregate-validation.json'):
                        common.require(common.digest(output / 'workers-4' / name) == common.digest(mode / name),
                            f'Worker modes changed exact {name}')
        compared = comparison(reports)
        if args.root_process_cpu:
            compared['diagnostic_root_process_cpu'] = dict(excluded_from_primary=True,
                modes={str(workers): reports[workers]['diagnostic']['root_process_cpu'] for workers in WORKER_MODES})
        save(output / 'comparison.json', compared)
        manifest['outputs'] = {str(path.relative_to(output)): common.pin(path)
            for workers in WORKER_MODES for path in (output / f'workers-{workers}').iterdir() if path.is_file()}
        manifest['outputs']['comparison.json'] = common.pin(output / 'comparison.json')
        manifest.update(completed=True, all_children_reaped=True, aggregate_proofs_accepted=True,
            messages=messages, pending_native_checks=reports[4]['pending_native_checks'],
            cross_mode_proof_header_statement_geometry_exact=True,
            timing_scope='Pack/prove CPU+wall; separate verify/setup/geometry; WG excluded; diagnostic excluded from primary')
    except BaseException as error:
        active = manifest.pop('active', None)
        if active:
            manifest['stopped_child'] = dict(active, process_group_killed_and_reaped=True)
        manifest.update(completed=False, all_children_reaped=True, failure=repr(error))
        save(output / 'manifest.json', manifest)
        print(json.dumps(dict(event='failed', failure=repr(error), output=str(output))), file=sys.stderr, flush=True)
        return 130 if isinstance(error, KeyboardInterrupt) else 1
    save(output / 'manifest.json', manifest)
    print(json.dumps(dict(event='passed', messages=messages, workers=list(WORKER_MODES),
        pending_native_checks=reports[4]['pending_native_checks'], output=str(output))), flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
