#!/usr/bin/env python3
"""Serial allocator-chained historical admitted-message WG; no proof/block-validity claim."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import signal
import subprocess
import sys
import time

import message_prefix_run as single

ARTIFACT_ROOT = Path('/home/codex/work/evm-message-proof-artifacts')


def write_json(path, value):
    temporary = path.with_suffix(path.suffix + '.tmp')
    temporary.write_text(json.dumps(value, indent=2) + '\n')
    os.replace(temporary, path)


def claim_and_payload(path, array_key, payload_sha):
    """Read only the small typed claim; stream-hash the original compact array."""
    prefix = b'{"claim":'
    separator = b',"' + array_key.encode('ascii') + b'":'
    with path.open('rb') as stream:
        buffered = b''
        while True:
            block = stream.read(65536)
            single.require(block, f'Missing typed claim in {path}')
            buffered += block
            single.require(buffered.startswith(prefix) and len(buffered) <= 8 << 20,
                'Unexpected/oversized typed witness claim header')
            try:
                claim, end = json.JSONDecoder().raw_decode(buffered[len(prefix):].decode('ascii'))
            except json.JSONDecodeError:
                continue
            offset = len(prefix) + end
            if len(buffered) < offset + len(separator):
                continue
            single.require(buffered[offset:offset + len(separator)] == separator,
                'Typed witness/plan has unexpected fields/order')
            offset += len(separator)
            break
        size = path.stat().st_size
        single.require(size > offset + 1, 'Typed witness/plan array is missing')
        stream.seek(offset)
        remaining = size - offset - 1
        digest = hashlib.sha256()
        first = True
        while remaining:
            block = stream.read(min(1 << 20, remaining))
            single.require(block and (not first or block.startswith(b'[')), 'Truncated typed array')
            first = False
            digest.update(block)
            remaining -= len(block)
        single.require(stream.read() == b'}' and digest.hexdigest() == payload_sha,
            'Typed witness/plan payload differs from retained frames/steps')
    return claim


def frame_geometry(path, components):
    """Stream the exact Vec<Vec<Vec<u64>>> without retaining a large frame table."""
    token = re.compile(rb'[0-9]+|[\[\],]|[ \r\n\t]+')
    counts, widths = [], []
    states, carry, done, words, frame_words = [], b'', False, 0, 0
    # State0: value or empty end;1: comma or end;2: value after comma.
    with path.open('rb') as stream:
        while True:
            block = stream.read(65536)
            chunk = carry + block
            carry = b''
            if block:
                tail = re.search(rb'[0-9]+$', chunk)
                if tail:
                    carry, chunk = tail.group(), chunk[:tail.start()]
            position = 0
            for match in token.finditer(chunk):
                single.require(match.start() == position, 'Unexpected byte in physical frames')
                position = match.end()
                value = match.group()
                if value.isspace():
                    continue
                single.require(not done, 'Trailing physical frame data')
                if value == b'[':
                    single.require(len(states) < 3 and (not states or states[-1] in (0, 2)),
                        'Physical frames have a different nested-array schema')
                    if states:
                        states[-1] = 1
                    if len(states) == 1:
                        counts.append(0)
                        widths.append(None)
                    elif len(states) == 2:
                        counts[-1] += 1
                        frame_words = 0
                    states.append(0)
                elif value == b']':
                    single.require(states and states[-1] in (0, 1), 'Invalid frame array end')
                    if len(states) == 3:
                        single.require(widths[-1] in (None, frame_words), 'Component frame widths differ')
                        widths[-1] = frame_words
                    states.pop()
                    done = not states
                elif value == b',':
                    single.require(states and states[-1] == 1, 'Invalid frame separator')
                    states[-1] = 2
                else:
                    single.require(len(states) == 3 and states[-1] in (0, 2)
                        and (value == b'0' or not value.startswith(b'0'))
                        and (len(value) < 20 or len(value) == 20 and value <= b'18446744073709551615'),
                        'Physical word is not an unsigned64 scalar')
                    states[-1] = 1
                    words += 1
                    frame_words += 1
            single.require(position == len(chunk), 'Physical frame tokenization gap')
            if not block:
                break
    single.require(done and not carry and len(counts) == components, 'Physical component count/schema differs')
    return dict(counts=counts, widths=widths, visits=sum(counts), witness_words=words,
        active_components=sum(count > 0 for count in counts))


def prepare_inputs(args):
    batch_info = single.pin(args.provider_batch_report, args.provider_batch_report_sha256)
    batch = json.loads(args.provider_batch_report.read_bytes())
    single.require(batch['status'] == 'passed' and batch['all_children_reaped']
        and batch['messages'] == len(batch['completed']) == 30, 'Provider batch is not complete/ordered')
    selected, common = [], None
    for index, item in enumerate(batch['completed']):
        single.require(item['transaction_index'] == index, 'Provider batch index gap')
        manifest = single.pin(item['manifest']['path'], item['manifest']['sha256'])
        data_info = single.pin(item['data']['path'], item['data']['sha256'])
        metadata = json.loads(Path(manifest['path']).read_bytes())
        data = json.loads(Path(data_info['path']).read_bytes())
        single.require(metadata['schema_version'] == data['schema_version'] == 2
            and metadata['transaction_index'] == data['transaction_index'] == index
            and metadata['output_sha256'] == data_info['sha256']
            and data['transaction_hash'] == metadata['transaction_hash'] == item['transaction_hash']
            and data['roots'] == metadata['roots'] == item['roots']
            and data['provenance'] == metadata['inputs'], 'Checked provider data identity mismatch')
        inputs = {name: single.pin(metadata['inputs'][name]['path'], metadata['inputs'][name]['sha256'])
            for name in ('bundle', 'facts', 'phases', 'trace', 'resources')}
        shared = {name: inputs[name] for name in ('bundle', 'facts', 'phases')}
        single.require(common is None or common == shared, 'Provider batch mixed common block inputs')
        common = shared
        selected.append(dict(index=index, transaction_hash=item['transaction_hash'],
            input_manifest=manifest, trie_inputs=data_info, inputs=inputs))
    return batch_info, selected


def validate_output(fragment, item, initial_owner):
    outputs = {path.name: single.pin(path) for path in fragment.iterdir() if path.is_file()}
    for name in ('frames.json', 'steps.json', 'message-witness.json', 'message-plan.json', 'report.json'):
        single.require(name in outputs, f'Full validated message output missing: {name}')
    # The pinned Rust driver writes these typed artifacts ONLY after actual
    # message_witness::validate. Neither host success nor a report flag is used
    # to authorize allocator chaining. Check the actual typed output and arrays.
    claim = claim_and_payload(fragment / 'message-witness.json', 'frames', outputs['frames.json']['sha256'])
    planned = claim_and_payload(fragment / 'message-plan.json', 'steps', outputs['steps.json']['sha256'])
    data = json.loads(Path(item['trie_inputs']['path']).read_bytes())
    candidate = data['candidate_message']
    single.require(claim == planned and all(claim[key] == candidate[key]
        for key in ('admission', 'expected', 'old_root', 'new_root')),
        'Actual typed claim differs from independent selected inputs/public outcome')
    final_owner = claim['final_next_owner']
    single.require(type(final_owner) is int and initial_owner < final_owner < 1 << 48
        and claim['initial_next_owner'] == initial_owner, 'Actual allocator endpoints do not chain')
    receipts = claim.get('native_receipts', [])
    single.require(len(receipts) == (1 if item['index'] in (16, 22) else 0),
        'Actual typed native receipt extent differs from the pinned messages')
    geometry = frame_geometry(fragment / 'frames.json', 898)
    claim_path = fragment / 'claim.json'
    if claim_path.exists():
        single.require(json.loads(claim_path.read_bytes()) == claim,
            'Retained canonical claim differs from typed witness')
    else:
        write_json(claim_path, claim)
    return dict(transaction_index=item['index'], transaction_hash=item['transaction_hash'],
        initial_owner=initial_owner, final_owner=final_owner, outputs=outputs,
        claim=single.pin(fragment / 'claim.json'), geometry=geometry,
        pending_native_checks=len(receipts), independent_native_crypto_checked=False,
        runtime_full_message_validation='pinned Rust driver completed before typed artifact emission')


def checked_resume_inputs(prior, selected):
    """Retain exact completed inputs; only append suffix node preimages."""
    old_rows = prior['completed']
    single.require(isinstance(old_rows, list) and len(old_rows) < 30
        and all(row['transaction_index'] == index for index, row in enumerate(old_rows)),
        'Resume checkpoint must be an incomplete contiguous prefix')
    previous = prior['selected_inputs']
    single.require(isinstance(previous, list) and isinstance(selected, list)
        and len(previous) == len(selected) == 30
        and all(old['index'] == new['index'] == index
            for index, (old, new) in enumerate(zip(previous, selected))),
        'Resume selected inventories must both cover ordered0..29')
    count = len(old_rows)
    single.require(previous[:count] == selected[:count], 'Completed message inputs changed')
    changes = []
    for index, (old, new) in enumerate(zip(previous, selected)):
        single.require(set(old) == set(new) == {'index', 'transaction_hash', 'inputs', 'trie_inputs', 'input_manifest'}
            and old['transaction_hash'] == new['transaction_hash'] and old['inputs'] == new['inputs'],
            'Resume transaction or bundle/facts/phases/trace/resource pins changed')
        if old == new:
            continue
        single.require(index >= count, 'Cannot replace a completed provider input')
        for info in (old['trie_inputs'], old['input_manifest'], new['trie_inputs'], new['input_manifest']):
            single.pin(info['path'], info['sha256'])
        before = json.loads(Path(old['trie_inputs']['path']).read_bytes())
        after = json.loads(Path(new['trie_inputs']['path']).read_bytes())
        metadata = {'nodes', 'source_commit', 'helper_sha256', 'node_export'}
        single.require({key: value for key, value in before.items() if key not in metadata}
            == {key: value for key, value in after.items() if key not in metadata},
            'Suffix provider changed P/Q, accounts, storage, code, admission/outcome or original provenance')
        old_nodes, new_nodes = before['nodes'], after['nodes']
        single.require(isinstance(old_nodes, dict) and isinstance(new_nodes, dict)
            and all(new_nodes.get(key) == value for key, value in old_nodes.items())
            and isinstance(after.get('node_export'), dict),
            'Suffix provider must preserve all old preimages and record explicit node_export provenance')
        changes.append(dict(transaction_index=index,
            previous={key: old[key] for key in ('trie_inputs', 'input_manifest')},
            current={key: new[key] for key in ('trie_inputs', 'input_manifest')},
            old_node_count=len(old_nodes), new_node_count=len(new_nodes),
            added_node_digests=sorted(set(new_nodes) - set(old_nodes)),
            producer_source_commits=dict(previous=before['source_commit'], current=after['source_commit']),
            producer_helper_sha256=dict(previous=before['helper_sha256'], current=after['helper_sha256']),
            node_export=after['node_export']))
    return old_rows, changes


def retained_prefix(args, report, selected):
    """Reuse exact saved witnesses of the SAME fixed RCS; never repair frames.

    This is producer checkpoint recovery, not an acceptance decision. The
    aggregate proof producer must revalidate every retained witness under the
    actual fixed Program before proving it.
    """
    if args.resume_manifest is None:
        return []
    info = single.pin(args.resume_manifest, args.resume_manifest_sha256)
    single.require(info['bytes'] <= 8 << 20, 'Resume metadata exceeds byte bound')
    prior = json.loads(args.resume_manifest.read_bytes())
    old_rows, changes = checked_resume_inputs(prior, selected)
    single.require_fixed_runtime_scope(prior['source']['sha256'],
        prior['appended_worker']['sha256'], prior['guard_manifest']['sha256'])
    prior_origin = dict(runtime_manifest=prior['runtime_manifest'], core_source=prior['core_source'])
    checked_origins = {}
    def checked_origin(origin):
        key = (origin['runtime_manifest']['sha256'], origin['core_source'])
        if key not in checked_origins:
            checked_origins[key] = single.checked_runtime_origin(origin)
        else:
            single.pin(origin['runtime_manifest']['path'], key[0])
        return checked_origins[key]
    checked_origin(prior_origin)
    single.require(prior['initial_allocator'] == 1
        and prior['source']['sha256'] == report['source']['sha256']
        and prior['appended_worker']['sha256'] == report['appended_worker']['sha256']
        and prior['guard_manifest']['sha256'] == report['guard_manifest']['sha256'],
        'Resume checkpoint uses another fixed source/worker/guard')
    rows, owner = [], 1
    for index, old in enumerate(old_rows):
        single.require(old['transaction_index'] == index and old['initial_owner'] == owner,
            'Resume checkpoint has an index/allocator gap')
        for artifact in [old['claim'], *old['outputs'].values()]:
            single.pin(artifact['path'], artifact['sha256'])
        folder = Path(old['claim']['path']).resolve().parent
        single.require(ARTIFACT_ROOT in folder.parents,
            'Retained witness is outside the artifact root')
        checked = validate_output(folder, selected[index], owner)
        single.require(checked['geometry'] == old['geometry']
            and checked['claim']['sha256'] == old['claim']['sha256']
            and checked['final_owner'] == old['final_owner'],
            'Retained physical witness/counts/claim changed')
        checked['run'] = old['run']
        checked['checkpoint_manifest'] = info
        checked['producer_runtime'] = checked_origin(old.get('producer_runtime', prior_origin))
        checked['producer_source_commit'] = old.get('producer_source_commit', prior['driver_source_commit'])
        checked['producer_executable_sha256'] = old.get('producer_executable_sha256', prior['executable_sha256'])
        rows.append(checked)
        owner = checked['final_owner']
    single.require(owner == prior['next_allocator'], 'Checkpoint final allocator differs')
    report['resume_checkpoint'] = info
    report['resume_provider_input_changes'] = changes
    report['retained_producer_runtimes'] = list(checked_origins.values())
    report['retained_witnesses_require_actual_program_validation'] = True
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('runtime-manifest', 'source', 'source-manifest', 'guard-manifest',
                 'appended-worker', 'provider-batch-report', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--source-manifest-sha256', required=True)
    parser.add_argument('--provider-batch-report-sha256', required=True)
    parser.add_argument('--resume-manifest', type=Path)
    parser.add_argument('--resume-manifest-sha256')
    parser.add_argument('--timeout-seconds', type=int, default=1800)
    parser.add_argument('--compile-timeout-seconds', type=int, default=900)
    parser.add_argument('--batch-timeout-seconds', type=int, default=21600)
    args = parser.parse_args()
    single.require(bool(args.resume_manifest) == bool(args.resume_manifest_sha256),
        'Resume checkpoint requires both path and reviewed exact hash')
    single.require(1 <= args.timeout_seconds <= 3600 and 1 <= args.compile_timeout_seconds <= 1800
        and 1 <= args.batch_timeout_seconds <= 43200, 'Bounded controller deadlines required')
    for signum in (signal.SIGINT, signal.SIGTERM):
        signal.signal(signum, single.interrupted)
    args.source_sha256 = single.GUARDED_SHA
    args.guard_manifest_sha256 = single.GUARD_MANIFEST_SHA
    source = single.checked_source(args)
    worker = single.checked_worker(args.appended_worker, single.WORKER_SHA)
    runtime, libraries = single.checked_runtime(args.runtime_manifest)
    provider_batch, selected = prepare_inputs(args)
    output = args.output.resolve()
    single.require(ARTIFACT_ROOT in output.parents and not output.exists(), 'Fresh external HDD output required')
    output.mkdir(parents=True)
    (output / 'logs').mkdir()
    executable = output / 'indexed-message-prefix'
    command = single.compile_command(executable, libraries)
    source_files = {str(path.relative_to(single.ROOT)): single.digest(path)
        for path in [*(single.ROOT / 'benchmarks/real-transactions' / name for name in single.HELPERS),
            Path(single.__file__), Path(__file__), single.ROOT / 'benchmarks/real-transactions/tx29_message_run.py']}
    report = dict(schema_version=1, scope=__doc__, status='running', completed=[],
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=single.ROOT, text=True).strip(),
        source_files=source_files, runtime_manifest=single.pin(args.runtime_manifest),
        core_source=runtime['compiled_source_commit'],
        runtime_policy=single.runtime_identity(single.digest(args.runtime_manifest)),
        libraries=runtime['libraries'], source=source,
        resolver_manifest=single.pin(args.source_manifest, args.source_manifest_sha256),
        guard_manifest=single.pin(args.guard_manifest, single.GUARD_MANIFEST_SHA),
        appended_worker=worker, provider_batch=provider_batch, selected_inputs=selected,
        compile_command=command, compile_count=0, workers=4, concurrent_children=1,
        total_address_space_cap_bytes=24 << 30, child_address_space_cap_bytes=(24 << 30) - (256 << 20),
        no_backend_rebuild=True, proof_generated=False, transaction_admission_proved=False,
        preparation_and_fee_transitions_proved=False, full_block_validity=False,
        fixed_key_acceptance_claimed_by_controller=False, initial_allocator=1, next_allocator=1)
    write_json(output / 'manifest.json', report)
    deadline = time.monotonic() + args.batch_timeout_seconds
    resource.setrlimit(resource.RLIMIT_AS, (256 << 20, 24 << 30))
    aggregate = [0] * 898
    try:
        report['completed'] = retained_prefix(args, report, selected)
        for retained in report['completed']:
            aggregate = [a + b for a, b in zip(aggregate, retained['geometry']['counts'])]
            single.require(all(n <= 0xffffffff for n in aggregate), 'Retained count overflow')
            report['next_allocator'] = retained['final_owner']
        report['aggregate_counts'] = aggregate
        start_index = len(report['completed'])
        write_json(output / 'manifest.json', report)
        phases = [('compile_driver', command, args.compile_timeout_seconds)]
        for index in [0, *range(start_index + 1, 31)]:
            if index:
                item = selected[index - 1]
                fragment = output / f'transaction-{index - 1:02}'
                inputs = item['inputs']
                generation = [str(executable), '--source-sha256', source['sha256'],
                    '--appended-worker', worker['path'], worker['sha256'], '--indexed',
                    str(index - 1), str(report['next_allocator']), source['path'],
                    *(inputs[name]['path'] for name in ('bundle', 'facts', 'phases', 'trace', 'resources')),
                    str(fragment), item['trie_inputs']['path']]
                phases = [(f'generate_{index - 1:02}', generation, args.timeout_seconds)]
            for phase, current, timeout in phases:
                for relative, expected in source_files.items():
                    single.pin(single.ROOT / relative, expected)
                single.pin(source['path'], source['sha256'])
                single.pin(worker['path'], worker['sha256'])
                if index:
                    single.pin(executable, report['executable_sha256'])
                    for info in [item['trie_inputs'], item['input_manifest'], *inputs.values()]:
                        single.pin(info['path'], info['sha256'])
                remaining = min(timeout, deadline - time.monotonic())
                single.require(remaining > 0, 'Batch deadline reached')
                def started(pid):
                    report['active'] = dict(phase=phase, pid=pid, command=current)
                    write_json(output / 'manifest.json', report)
                    print(json.dumps(dict(event='started', phase=phase, pid=pid)), flush=True)
                with (output / 'logs' / f'{phase}.log').open('w') as log:
                    status, rss = single.run_bounded(current, log, remaining,
                        report['child_address_space_cap_bytes'], started)
                active = report.pop('active', None)
                report['last_run'] = dict(phase=phase, pid=active['pid'] if active else None,
                    returncode=status, peak_rss_kib=rss, reaped=True)
                single.require(status == 0, f'{phase} failed; retain logs and stop')
            if index == 0:
                report['compile_count'] = 1
                report['compile_run'] = report['last_run']
                report['executable_sha256'] = single.digest(executable)
            else:
                completed = validate_output(fragment, item, report['next_allocator'])
                completed['run'] = report['last_run']
                completed['producer_runtime'] = dict(runtime_manifest=report['runtime_manifest'],
                    core_source=report['core_source'])
                completed['producer_source_commit'] = report['driver_source_commit']
                completed['producer_executable_sha256'] = report['executable_sha256']
                updated = [old + count for old, count in zip(aggregate, completed['geometry']['counts'])]
                single.require(all(count <= 0xffffffff for count in updated), 'Aggregate visit count exceeds u32')
                aggregate = updated
                report['completed'].append(completed)
                report['next_allocator'] = completed['final_owner']
                report['aggregate_counts'] = aggregate
                write_json(output / 'manifest.json', report)
                print(json.dumps(dict(event='completed', transaction_index=index - 1,
                    visits=completed['geometry']['visits'], final_allocator=completed['final_owner'])), flush=True)
        report.update(status='passed', all_children_reaped=True, messages=30,
            pending_native_checks=sum(item['pending_native_checks'] for item in report['completed']))
    except BaseException as error:
        active = report.pop('active', None)
        if active:
            report['stopped_child'] = active
        report.update(status='cancelled' if isinstance(error, KeyboardInterrupt) else 'failed',
            failure=repr(error), all_children_reaped=True,
            messages=len(report['completed']), next_transaction_index=len(report['completed']))
        write_json(output / 'manifest.json', report)
        print(json.dumps(dict(event=report['status'], failure=repr(error), output=str(output))),
            file=sys.stderr, flush=True)
        return 130 if isinstance(error, KeyboardInterrupt) else 1
    write_json(output / 'manifest.json', report)
    print(json.dumps(dict(event='passed', messages=30, output=str(output), proof_generated=False)), flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
