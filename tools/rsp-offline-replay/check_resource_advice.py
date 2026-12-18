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
                for region in record['memory']:
                    if region.get('not_executed'):
                        assert 'before_blob' not in region and 'after_immediate_blob' not in region
                        continue
                    at, n = int(region['captured_offset'], 16), int(region['captured_length'], 16)
                    offset, length = int(region['offset'], 16), int(region['length'], 16)
                    assert n == 0 or at % 32 == n % 32 == 0
                    assert length == 0 or at <= offset <= offset + length <= at + n
                    before, after = blob(region['before_blob']), blob(region['after_immediate_blob'])
                    assert len(before) == len(after) == n
                    if record['key']['opcode'] in ['0x20', '0x51', '0xf3', '0xfd']:
                        assert before == after, 'read-only memory operand changed'
                    memory_ranges += 1
                for source in record['immutable_sources']:
                    if source.get('not_executed'):
                        assert 'source_blob' not in source
                    else:
                        data = blob(source['source_blob'])
                        if not source['zero_padding']:
                            assert int(source['offset'], 16) + int(source['length'], 16) <= len(data)
                if record['storage'] is not None:
                    storage_ops += 1
                    st = record['storage']
                    if st['access_observed']:
                        assert st['before']['original'] == st['after']['original']
                        assert st['after']['cold'] is False and st['after']['cached'] is True
            elif event == 'call_start':
                frame = record['host_frame_id']; assert frame not in starts
                starts[frame] = record; blob(record['calldata_blob'])
                if record['origin'] is not None:
                    step(record['origin'])
            elif event == 'call_end':
                frame = record['host_frame_id']; assert frame in starts and frame not in ends
                ends[frame] = record; blob(record['returndata_blob'])
            elif event == 'call_resume':
                step(record['key']); step(record['resumed_before_key'])
                assert record['child_host_frame_id'] in ends
                assert len(blob(record['after_completion_blob'])) == record['output_memory_length']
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
