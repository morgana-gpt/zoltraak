#!/usr/bin/env python3
"""Check one resource capture against checked execution and full v2 step keys."""
import argparse
import copy
import hashlib
import json
from pathlib import Path

OPS = {0x20, 0x31, 0x37, 0x39, *range(0x3b, 0x40), 0x47, *range(0x51, 0x56),
       *range(0xa0, 0xa5), *range(0xf1, 0xf5), 0xfa, 0xfd}


def load(path):
    return json.loads(Path(path).read_text())


def sha(path):
    with Path(path).open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def no_times(value):
    value = copy.deepcopy(value)
    value.pop('wall_ms', None)
    for tx in value['transactions']:
        tx.pop('host_execution_ms', None)
    return value


def operand(row, index):
    assert index < len(row['top17_stack']), ('unavailable v2 operand', row['sequence'], index)
    return int(row['top17_stack'][index], 16)


def memory_operand(row, role):
    op = int(row['opcode'], 16)
    if op in (0x51, 0x52):
        assert role == 'word'
        return operand(row, 0), 32
    if op == 0x53:
        assert role == 'byte'
        return operand(row, 0), 1
    if op in (0x20, 0xf3, 0xfd, *range(0xa0, 0xa5)):
        assert role == 'read'
        return operand(row, 0), operand(row, 1)
    if op in (0x37, 0x39, 0x3e):
        assert role == 'copy_destination'
        return operand(row, 0), operand(row, 2)
    if op == 0x3c:
        assert role == 'copy_destination'
        return operand(row, 1), operand(row, 3)
    assert op in (0xf1, 0xf2, 0xf4, 0xfa)
    first = 3 if op in (0xf1, 0xf2) else 2
    assert role in ('call_input', 'call_output')
    first += 2 if role == 'call_output' else 0
    return operand(row, first), operand(row, first + 1)


def source_operand(row):
    op = int(row['opcode'], 16)
    assert op in (0x37, 0x39, 0x3c, 0x3e)
    role = {0x37: 'calldata', 0x39: 'code', 0x3c: 'external_code', 0x3e: 'returndata'}[op]
    first = 2 if op == 0x3c else 1
    return role, operand(row, first), operand(row, first + 1), op != 0x3e


def source_slice(data, offset, length, zero_padding):
    if not zero_padding:
        assert offset + length <= len(data)
        return data[offset:offset + length]
    live = data[offset:offset + length] if offset < len(data) else b''
    return live + bytes(length - len(live))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--reference', required=True, type=Path)
    p.add_argument('--steps', required=True, type=Path)
    p.add_argument('--capture', required=True, type=Path)
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    old = load(args.reference / 'report.json')
    new = load(args.capture / 'report.json')
    assert no_times(old) == no_times(new), 'execution/strictDB/receipt/refund report changed'
    assert len(old['transactions']) == new['transactions_executed'] == 30
    for name in ['final-account-changes.json', *(f'state-delta-{i:02}.json' for i in range(30))]:
        assert sha(args.reference / name) == sha(args.capture / name), name
    reports = []
    for index, tx in enumerate(old['transactions']):
        advice_path = args.capture / f'resource-advice-{index:02}.json'
        advice = load(advice_path)
        trace = load(args.steps / f'transaction-{index:02}.json')['trace']
        assert len(trace['steps']) == trace['steps_total'], 'full step-key trace required'
        assert advice['complete'] and advice['error'] is None
        assert advice['transaction_index'] == index and advice['transaction_hash'] == tx['hash']
        assert advice['bundle_sha256'] == old['bundle_sha256']
        assert not any(advice[k] for k in ['pending_steps', 'pending_calls', 'pending_resumes'])
        assert len(advice['records']) <= advice['record_limit']
        blobs = {key: bytes.fromhex(raw.removeprefix('0x')) for key, raw in advice['blobs'].items()}
        for key, raw in blobs.items():
            assert hashlib.sha256(raw).hexdigest() == key
            assert len(raw) <= advice['range_limit_bytes']
        assert sum(map(len, blobs.values())) == advice['unique_blob_bytes'] <= advice['blob_limit_bytes']

        def blob(ref):
            raw = blobs[ref['sha256']]
            assert len(raw) == ref['bytes']
            return raw

        def step(key):
            row = trace['steps'][key['sequence']]
            assert all(row[k] == key[k] for k in ['sequence', 'host_frame_id', 'pc', 'opcode'])
            return row

        expected_steps = {row['sequence'] for row in trace['steps'] if int(row['opcode'], 16) in OPS}
        seen = set()
        starts, ends, resumes = {}, {}, 0
        memory_ranges, storage_ops = 0, 0
        memory_views = {}
        return_buffers = {}
        for record in advice['records']:
            event = record['event']
            if event == 'resource_step':
                row = step(record['key'])
                sequence = row['sequence']
                assert sequence not in seen
                seen.add(sequence)
                for left, right in [('gas_before', 'gas_remaining_before'), ('gas_after_opcode', 'gas_remaining_after_opcode'),
                                    ('memory_bytes_before', 'memory_bytes_before'), ('memory_bytes_after_opcode', 'memory_bytes_after_opcode'),
                                    ('instruction_result', 'instruction_result')]:
                    assert record[left] == row[right], (index, sequence, left)
                op = int(row['opcode'], 16)
                executed = row['instruction_result'] in ('Continue', 'Return', 'Revert', 'CallOrCreate')
                expected_roles = (['word'] if op in (0x51, 0x52) else ['byte'] if op == 0x53 else
                                  ['read'] if op in (0x20, 0xf3, 0xfd, *range(0xa0, 0xa5)) else
                                  ['copy_destination'] if op in (0x37, 0x39, 0x3c, 0x3e) else
                                  ['call_input', 'call_output'] if op in (0xf1, 0xf2, 0xf4, 0xfa) else [])
                if executed:
                    assert [r['role'] for r in record['memory']] == expected_roles
                    assert len(record['immutable_sources']) == int(op in (0x37, 0x39, 0x3c, 0x3e))
                    assert (record['storage'] is not None) == (op in (0x54, 0x55))
                if op == 0x3d and executed:
                    assert int(row['top17_stack_after_opcode'][0], 16) == len(return_buffers.get(row['host_frame_id'], b''))
                for region in record['memory']:
                    offset, length = int(region['offset'], 16), int(region['length'], 16)
                    assert (offset, length) == memory_operand(row, region['role'])
                    if region.get('not_executed'):
                        assert 'before_blob' not in region and 'after_immediate_blob' not in region
                        continue
                    at, n = int(region['captured_offset'], 16), int(region['captured_length'], 16)
                    assert n == 0 or at % 32 == n % 32 == 0
                    assert length == 0 or at <= offset <= offset + length <= at + n
                    before, after = blob(region['before_blob']), blob(region['after_immediate_blob'])
                    assert len(before) == len(after) == n
                    if n:
                        assert at + n <= row['memory_bytes_after_opcode']
                        live_before = min(n, max(0, row['memory_bytes_before'] - at))
                        assert before[live_before:] == bytes(n - live_before), 'unallocated pre-memory is not zero'
                    start = offset - at if length else 0
                    view_before, view_after = before[start:start + length], after[start:start + length]
                    memory_views[(sequence, region['role'])] = (view_before, view_after)
                    if op in (0x20, 0x51, 0xf3, 0xfd, *range(0xa0, 0xa5)) or region['role'] in ('call_input', 'call_output'):
                        assert before == after, 'read-only memory operand changed'
                    if op == 0x51:
                        assert len(view_before) == 32
                        assert int.from_bytes(view_before, 'big') == int(row['top17_stack_after_opcode'][0], 16)
                    if op in (0x52, 0x53):
                        written = operand(row, 1).to_bytes(32, 'big') if op == 0x52 else bytes([operand(row, 1) & 255])
                        expected = bytearray(before)
                        expected[start:start + length] = written
                        assert after == bytes(expected), 'store changed bytes outside its exact logical write'
                    if op in (0x37, 0x39, 0x3c, 0x3e):
                        assert len(record['immutable_sources']) == 1
                        source = record['immutable_sources'][0]
                        role, source_offset, source_length, padded = source_operand(row)
                        assert source['role'] == role and int(source['offset'], 16) == source_offset
                        assert int(source['length'], 16) == source_length == length and source['zero_padding'] == padded
                        expected = bytearray(before)
                        expected[start:start + length] = source_slice(blob(source['source_blob']), source_offset, length, padded)
                        assert after == bytes(expected), 'copy differs from immutable source or changes aligned neighbors'
                    memory_ranges += 1
                for source in record['immutable_sources']:
                    role, source_offset, source_length, padded = source_operand(row)
                    assert (source['role'], int(source['offset'], 16), int(source['length'], 16), source['zero_padding']) == (role, source_offset, source_length, padded)
                    if source.get('not_executed'):
                        assert 'source_blob' not in source
                    else:
                        data = blob(source['source_blob'])
                        if source['role'] == 'calldata':
                            assert data == blob(starts[row['host_frame_id']]['calldata_blob'])
                        if source['role'] == 'returndata':
                            assert data == return_buffers.get(row['host_frame_id'], b'')
                        if not source['zero_padding']:
                            assert int(source['offset'], 16) + int(source['length'], 16) <= len(data)
                if record['storage'] is not None:
                    storage_ops += 1
                    st = record['storage']
                    assert int(row['opcode'], 16) in (0x54, 0x55)
                    assert st['address'] == row['storage_address'] and int(st['key'], 16) == operand(row, 0)
                    if row['opcode'] == '0x55':
                        assert int(st['new_operand'], 16) == operand(row, 1)
                    else:
                        assert st['new_operand'] is None
                    if st['access_observed']:
                        assert st['before']['original'] == st['after']['original']
                        assert st['after']['cold'] is False and st['after']['cached'] is True
                        if row['opcode'] == '0x54':
                            assert st['before']['current'] == st['after']['current']
                            if row['instruction_result'] == 'Continue':
                                assert int(row['top17_stack_after_opcode'][0], 16) == int(st['before']['current'], 16)
                        else:
                            assert int(st['after']['current'], 16) == operand(row, 1)
            elif event == 'call_start':
                frame = record['host_frame_id']; assert frame not in starts
                starts[frame] = record; blob(record['calldata_blob'])
                if record['origin'] is not None:
                    origin = step(record['origin'])
                    sequence = origin['sequence']
                    assert blob(record['calldata_blob']) == memory_views[(sequence, 'call_input')][0]
                    offset, length = memory_operand(origin, 'call_output')
                    assert record['return_memory_length'] == length
                    assert length == 0 or record['return_memory_offset'] == offset
            elif event == 'call_end':
                frame = record['host_frame_id']; assert frame in starts and frame not in ends
                ends[frame] = record; blob(record['returndata_blob'])
                parent = record['parent_host_frame_id']
                if parent is not None:
                    return_buffers[parent] = blob(record['returndata_blob'])
            elif event == 'call_resume':
                origin = step(record['key']); step(record['resumed_before_key'])
                assert record['child_host_frame_id'] in ends
                before = memory_views[(origin['sequence'], 'call_output')][1]
                output = blob(ends[record['child_host_frame_id']]['returndata_blob'])
                after = blob(record['after_completion_blob'])
                assert len(after) == record['output_memory_length'] == len(before)
                copied = record['copied_bytes']
                assert copied == min(len(before), len(output))
                assert after == output[:copied] + before[copied:], 'CALL changed uncopied output-memory tail'
                resumes += 1
            else:
                raise AssertionError(event)
        assert seen == expected_steps
        assert len(starts) == len(ends) == tx['trace']['calls_total']
        for call in tx['trace']['calls']:
            frame = call['host_frame_id']
            if call['event'] == 'call':
                actual = starts[frame]
                assert len(blob(actual['calldata_blob'])) == call['input_bytes']
                for key in ['parent_host_frame_id', 'code_address', 'storage_address', 'caller', 'scheme', 'is_static']:
                    assert actual[key] == call[key]
                assert actual['gas_in'] == call['gas_limit']
                if call['native_input'] is not None:
                    assert blob(actual['calldata_blob']) == bytes.fromhex(call['native_input'][2:])
            else:
                assert call['event'] == 'call_end'
                actual = ends[frame]
                assert actual['result'] == call['result'] and actual['gas_out'] == call['gas_remaining']
                assert actual['refund_counter_before_cap'] == call['refund_counter_before_cap']
                assert len(blob(actual['returndata_blob'])) == call['output_bytes']
                if call['native_output'] is not None:
                    assert blob(actual['returndata_blob']) == bytes.fromhex(call['native_output'][2:])
        assert resumes == sum(row['parent_host_frame_id'] is not None for row in starts.values())
        reports.append(dict(index=index, records=len(advice['records']), resource_steps=len(seen),
                            memory_ranges=memory_ranges, storage_ops=storage_ops, calls=len(starts), resumes=resumes,
                            unique_blob_bytes=advice['unique_blob_bytes'], optional_account_gaps=advice['optional_unloaded_call_account_snapshots'],
                            advice_sha256=sha(advice_path)))
    result = dict(completed=True, scope='Exact host-execution/resource-advice consistency, not RCS witness validity',
                  reference_report_sha256=sha(args.reference/'report.json'), capture_report_sha256=sha(args.capture/'report.json'),
                  transactions=reports)
    args.output.write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps(dict(completed=True, transactions=30, output=str(args.output))))


if __name__ == '__main__':
    main()
