#!/usr/bin/env python3
"""Read-only host-frontier inventory; these are NOT generated RCS visits."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path

EMPTY_CODE = '0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470'


def load(path):
    raw = path.read_bytes()
    return json.loads(raw), hashlib.sha256(raw).hexdigest()


def inventory(bundle_path, traces, resources):
    bundle, bundle_sha = load(bundle_path)
    baseline, _ = load(traces / 'transaction-00.json')
    baseline_ops = {step['opcode'] for step in baseline['trace']['steps']}
    results = []
    for index, envelope in enumerate(bundle['transactions']):
        tx = envelope['original_transaction']
        host, host_sha = load(traces / f'transaction-{index:02d}.json')
        advice, advice_sha = load(resources / f'resource-advice-{index:02d}.json')
        assert host['index'] == advice['transaction_index'] == index
        assert host['hash'] == advice['transaction_hash'] == tx['hash']
        assert advice['bundle_sha256'] == bundle_sha and advice['complete'] and advice['error'] is None
        steps = host['trace']['steps']
        assert len(steps) == host['trace']['steps_total']
        assert all(step['sequence'] == sequence for sequence, step in enumerate(steps))
        by_sequence = {record['key']['sequence']: record for record in advice['records']
                       if record['event'] == 'resource_step'}
        calls = []
        for record in advice['records']:
            if record['event'] != 'call_start' or record['parent_host_frame_id'] is None:
                continue
            origin = record['origin']
            step = steps[origin['sequence']]
            resource = by_sequence.get(origin['sequence'])
            assert step['host_frame_id'] == origin['host_frame_id'] == record['parent_host_frame_id']
            assert step['pc'] == origin['pc'] and step['opcode'] == origin['opcode']
            before = [] if resource is None else [row['before'] for row in resource['accounts']
                       if row['address'] == record['code_address'] and row['before_error'] is None]
            flags = []
            if origin['opcode'] not in ('0xf1', '0xf4', '0xfa'):
                flags.append('different_call_family')
            if len(before) != 1 or before[0] is None:
                flags.append('target_before_snapshot_unknown')
            else:
                if before[0]['cold']:
                    flags.append('cold_target')
                if before[0]['code_hash'] == EMPTY_CODE:
                    flags.append('empty_code_or_native')
            if origin['opcode'] in ('0xf1', '0xf2') and int(step['top17_stack'][2], 16):
                flags.append('explicit_value')
            if resource is None or resource['memory_bytes_before'] != resource['memory_bytes_after_opcode']:
                flags.append('call_memory_growth_or_unknown')
            calls.append(dict(sequence=origin['sequence'], opcode=origin['opcode'],
                host_parent=record['parent_host_frame_id'], host_child=record['host_frame_id'],
                code_address=record['code_address'], storage_address=record['storage_address'],
                scheme=record['scheme'], frontier_flags=flags))
        opcodes = Counter(step['opcode'] for step in steps)
        terminals = [dict(sequence=s['sequence'], opcode=s['opcode'], result=s['instruction_result'],
                         host_frame=s['host_frame_id']) for s in steps
                     if s['instruction_result'] not in ('Continue', 'CallOrCreate')]
        new_ops = sorted(set(opcodes) - baseline_ops)
        results.append(dict(transaction_index=index, transaction_hash=tx['hash'],
            caller=tx['from'], target=tx['to'], value=tx['value'],
            steps=len(steps), host_frames=len({s['host_frame_id'] for s in steps}),
            opcode_counts=dict(sorted(opcodes.items())), new_opcode_bytes_vs_tx0=new_ops,
            first_new_opcode=next((dict(sequence=s['sequence'], opcode=s['opcode'], pc=s['pc'])
                for s in steps if s['opcode'] in new_ops), None),
            call_sites=calls, terminals=terminals,
            first_call_frontier=next((c for c in calls if c['frontier_flags']), None),
            root_terminal=terminals[-1] if terminals else None,
            input_sha256=dict(host=host_sha, resources=advice_sha)))
    return dict(schema_version=1, bundle_sha256=bundle_sha, transactions=results,
        source_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        scope='Read-only actual host trace/advice shapes; no RCS visits, witness generation, execution or proof',
        limitations=['Matching opcode bytes is not proof of supported conformations or helper advice',
            'Host target snapshots are observations, never resource/clock/code-handle authority',
            'Root RETURN and exceptional terminals remain separate driver domains'])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--traces', type=Path, required=True)
    parser.add_argument('--resources', type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(inventory(args.bundle, args.traces, args.resources), sort_keys=True, indent=2))
