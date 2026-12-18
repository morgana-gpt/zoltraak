#!/usr/bin/env python3
"""One actual898 witness-batch old-Rs64 aggregate proof gate; no outer block acceptance."""
import argparse
import json
from pathlib import Path
import resource
import signal
import subprocess
import sys

import message_prefix_run as common

BASE_SHA = common.RESOLVER_SHA
BOUNDARIES_SHA = '28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d'
ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts')


def save(path, manifest):
    path.write_text(json.dumps(manifest, indent=2) + '\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('runtime-manifest', 'base', 'guarded', 'worker', 'guard-manifest',
                 'boundaries', 'witness-batch-manifest', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--witness-batch-manifest-sha256', required=True)
    parser.add_argument('--benchmark', action='store_true',
        help='One warmup, three untraced complete producers and one separate exact diagnostic')
    parser.add_argument('--compile-timeout-seconds', type=int, default=900)
    parser.add_argument('--proof-timeout-seconds', type=int, default=1800)
    args = parser.parse_args()
    for signum in (signal.SIGTERM, signal.SIGINT):
        signal.signal(signum, common.interrupted)
    common.require(1 <= args.compile_timeout_seconds <= 1800
        and 1 <= args.proof_timeout_seconds <= 7200, 'Bounded correctness-gate deadline required')
    output = args.output.resolve()
    common.require(ARTIFACT_ROOT in output.parents and not output.exists(), 'Fresh external HDD output required')
    inputs = {name: common.pin(path, expected) for name, path, expected in (
        ('base', args.base, BASE_SHA), ('guarded', args.guarded, common.GUARDED_SHA),
        ('worker', args.worker, common.WORKER_SHA),
        ('guard_manifest', args.guard_manifest, common.GUARD_MANIFEST_SHA),
        ('boundaries', args.boundaries, BOUNDARIES_SHA),
        ('witness_batch_manifest', args.witness_batch_manifest, args.witness_batch_manifest_sha256))}
    batch = json.loads(args.witness_batch_manifest.read_bytes())
    common.require(batch['status'] == 'passed' and batch['all_children_reaped']
        and batch['messages'] == 30 and len(batch['completed']) == 30
        and batch['source']['sha256'] == common.GUARDED_SHA
        and batch['appended_worker']['sha256'] == common.WORKER_SHA
        and batch['guard_manifest']['sha256'] == common.GUARD_MANIFEST_SHA,
        'Require the complete actual guarded898 witness batch before proof production')
    common.require_fixed_runtime_scope(batch['source']['sha256'],
        batch['appended_worker']['sha256'], batch['guard_manifest']['sha256'])
    batch_origin = dict(runtime_manifest=batch['runtime_manifest'], core_source=batch['core_source'])
    producer_runtimes = {}
    for origin in [batch_origin, *(item.get('producer_runtime', batch_origin) for item in batch['completed'])]:
        key = (origin['runtime_manifest']['sha256'], origin['core_source'])
        if key not in producer_runtimes:
            producer_runtimes[key] = common.checked_runtime_origin(origin)
        else:
            common.pin(origin['runtime_manifest']['path'], key[0])
    witness_inputs = []
    for index, item in enumerate(batch['completed']):
        common.require(item['transaction_index'] == index, 'Actual witness order/index differs')
        info = item['outputs']['message-witness.json']
        witness_inputs.append(common.pin(info['path'], info['sha256']))
    runtime, libraries = common.checked_runtime(args.runtime_manifest)
    tracing = [record for record in runtime['libraries'] if record['target'] == 'tracing']
    common.require(len(tracing) == 1, 'Require the unique frozen tracing library')
    tracing = common.pin(tracing[0]['frozen'], tracing[0]['sha256'])
    driver = common.ROOT / 'benchmarks/real-transactions/message_batch_proof.rs'
    helper = common.ROOT / 'benchmarks/real-transactions/message_claim.rs'
    source_files = {str(path.relative_to(common.ROOT)): common.digest(path)
        for path in (driver, helper, common.ROOT / 'benchmarks/real-transactions/message_batch_metrics.rs',
            common.ROOT / 'benchmarks/common-layer-profile/support/profile.rs', Path(__file__), Path(common.__file__),
            common.ROOT / 'benchmarks/real-transactions/tx29_message_run.py')}
    output.mkdir(parents=True)
    executable = output / 'actual-message-batch-proof'
    compile_command = common.compile_command(executable, libraries)
    compile_command[compile_command.index(str(common.ROOT / 'benchmarks/real-transactions/tx0_entry_prefix.rs'))] = str(driver)
    compile_command += ['--extern', f"tracing={tracing['path']}"]
    produce = [str(executable), *(['--benchmark'] if args.benchmark else []),
        inputs['base']['path'], inputs['guarded']['path'],
        inputs['worker']['path'], inputs['guard_manifest']['path'], inputs['boundaries']['path'],
        inputs['witness_batch_manifest']['path'], args.witness_batch_manifest_sha256,
        str(output / 'proof')]
    manifest = dict(schema_version=1, scope=__doc__, completed=False,
        source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=common.ROOT, text=True).strip(),
        source_files=source_files, inputs=inputs, witness_inputs=witness_inputs,
        runtime_manifest=common.pin(args.runtime_manifest), core_source=runtime['compiled_source_commit'],
        runtime_policy=common.runtime_identity(common.digest(args.runtime_manifest)),
        retained_producer_runtimes=list(producer_runtimes.values()),
        retained_witnesses_require_actual_program_validation=True,
        benchmark=args.benchmark, sample_plan=dict(warmup=1 if args.benchmark else 0,
            measured_untraced=3 if args.benchmark else 1, separate_diagnostic=1 if args.benchmark else 0),
        witness_generation=dict(measured_here=False, source_manifest=inputs['witness_batch_manifest'],
            completed_runs=[dict(transaction_index=item['transaction_index'], run=item['run'])
                for item in batch['completed']],
            scope='External genuine WG runs; unavailable elapsed counters are not inferred or mixed with proof latency'),
        tracing_library=tracing,
        libraries=runtime['libraries'], compiler_environment=runtime['compiler_environment'],
        commands=dict(compile_driver=compile_command, validate_pack_prove_verify=produce),
        workers=4, total_address_space_cap_bytes=24 << 30,
        child_address_space_cap_bytes=(24 << 30) - (256 << 20),
        no_backend_rebuild=True, trace_regathered=False, source_frames_regenerated=False,
        transaction_admission_proved=False, preparation_and_fee_transitions_proved=False,
        full_block_validity=False, independent_native_crypto_checked=False, runs=[])
    save(output / 'manifest.json', manifest)
    resource.setrlimit(resource.RLIMIT_AS, (256 << 20, 24 << 30))
    try:
        for phase, command, timeout in [('compile_driver', compile_command, args.compile_timeout_seconds),
                ('validate_pack_prove_verify', produce, args.proof_timeout_seconds)]:
            for relative, expected in source_files.items():
                common.pin(common.ROOT / relative, expected)
            for info in [*inputs.values(), *witness_inputs]:
                common.pin(info['path'], info['sha256'])
            def started(pid):
                manifest['active'] = dict(phase=phase, pid=pid)
                save(output / 'manifest.json', manifest)
                print(json.dumps(dict(event='started', phase=phase, pid=pid)), flush=True)
            with (output / f'{phase}.log').open('w') as log:
                status, rss = common.run_bounded(command, log, timeout,
                    manifest['child_address_space_cap_bytes'], started)
            active = manifest.pop('active', None)
            manifest['runs'].append(dict(phase=phase, pid=active['pid'] if active else None,
                returncode=status, peak_rss_kib=rss, reaped=True))
            if executable.exists():
                if 'executable_sha256' in manifest:
                    common.pin(executable, manifest['executable_sha256'])
                manifest['executable_sha256'] = common.digest(executable)
            save(output / 'manifest.json', manifest)
            common.require(status == 0, f'{phase} failed; preserve logs and stop')
        report = json.loads((output / 'proof/report.json').read_bytes())
        common.require(report['accepted'] is True and report['source_components'] == 898
            and report['bridge_components'] == 912 and report['one_entry_count'] == 1
            and report['pending_native_checks'] == 2 and report['native_crypto_checked'] is False,
            'Actual aggregate proof report has a different conditional scope')
        common.require(report['benchmark'] is args.benchmark
            and len(report['untraced_samples']) == (4 if args.benchmark else 1)
            and all(sample['accepted'] is True and sample['traced'] is False
                and sample['warmup'] is (args.benchmark and index == 0)
                for index, sample in enumerate(report['untraced_samples'])),
            'Actual aggregate sample plan/acceptance differs')
        if args.benchmark:
            common.require(report['diagnostic']['excluded_from_primary'] is True
                and report['diagnostic']['accepted'] is True
                and report['diagnostic']['proof_bytes_exact'] is True
                and report['diagnostic']['header_exact'] is True,
                'Diagnostic must accept and preserve the exact untraced stream')
        manifest['outputs'] = {str(path.relative_to(output)): common.pin(path)
            for path in (output / 'proof').iterdir() if path.is_file()}
        manifest.update(completed=True, all_children_reaped=True, aggregate_proof_accepted=True,
            pending_native_checks=2, timing_scope='Separate untraced producer latencies and optional diagnostic; no block forecast')
    except BaseException as error:
        active = manifest.pop('active', None)
        if active:
            manifest['stopped_child'] = active
        manifest.update(completed=False, all_children_reaped=True, failure=repr(error))
        save(output / 'manifest.json', manifest)
        print(json.dumps(dict(event='failed', failure=repr(error), output=str(output))), file=sys.stderr, flush=True)
        return 130 if isinstance(error, KeyboardInterrupt) else 1
    save(output / 'manifest.json', manifest)
    print(json.dumps(dict(event='passed', messages=30, pending_native_checks=2, output=str(output))), flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
