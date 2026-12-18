#!/usr/bin/env python3
"""Check refund instrumentation against the accepted replay and summarize actual phases."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--reference', required=True, type=Path)
    parser.add_argument('--replay', required=True, type=Path)
    parser.add_argument('--boundaries', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    reference = json.loads((root / 'benchmarks/real-transactions/rsp-host-deltas-v1/summary.json').read_bytes())
    provenance = json.loads((args.replay / 'run-provenance.json').read_bytes())
    assert provenance['source_commit'] == '38e499b395bb446b430582e7c629eb5b90a1c5cc'
    assert provenance['bundle_sha256'] == reference['run_provenance']['bundle_sha256']
    records, counters = [], 0
    for expected in reference['transaction_files']:
        name = expected['name']
        before_raw, after_raw = (directory / name for directory in (args.reference, args.replay))
        before_raw, after_raw = before_raw.read_bytes(), after_raw.read_bytes()
        assert digest(before_raw) == expected['sha256'], name
        before, after = json.loads(before_raw), json.loads(after_raw)
        before.pop('host_execution_ms')
        after.pop('host_execution_ms')
        for event in after['trace']['calls']:
            if event['event'] in ('call_end', 'create_end'):
                value = event.pop('refund_counter_before_cap')
                assert isinstance(value, int) and -2**63 <= value < 2**63
                counters += 1
        assert before == after, name
        records.append(dict(name=name, reference_sha256=digest(before_raw), instrumented_sha256=digest(after_raw)))
    assert len(records) == 30
    for expected in reference['state_deltas']:
        name = expected['name']
        raw = (args.replay / name).read_bytes()
        assert digest(raw) == digest((args.reference / name).read_bytes()) == expected['sha256'], name
    assert digest((args.replay / 'final-account-changes.json').read_bytes()) == reference['final_account_changes_sha256']
    phases_raw = (args.boundaries / 'message-boundaries.json').read_bytes()
    phases = json.loads(phases_raw)
    keys = ['index', 'transaction_hash', 'before_root', 'prepared_root', 'message_root', 'settled_root',
            'intrinsic_gas', 'effective_gas_price', 'raw_refund', 'capped_refund', 'unused_gas', 'charged_gas']
    rows = [{key: row[key] for key in keys} for row in phases['transactions']]
    assert len(rows) == 30 and sum(row['charged_gas'] for row in rows) == reference['charged_block_gas']
    report = dict(schema_version=1,
        source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip(),
        replay_provenance=provenance, reference_transactions_checked=len(records),
        unchanged_transaction_fields='all fields except host_execution_ms and added pre-cap refund counters',
        unchanged_state_deltas=30, unchanged_final_change_sha256=reference['final_account_changes_sha256'],
        instrumented_call_counters=counters, message_boundaries_sha256=digest(phases_raw),
        tx29_adapter_sha256=digest((args.boundaries / 'tx29-adapter-input.json').read_bytes()),
        parent_root=phases['parent_root'], after_transactions_root=phases['after_transactions_root'],
        target_root=phases['target_root'], transaction_files=records, transactions=rows,
        capped_refund_transactions=[row['index'] for row in rows if row['raw_refund'] != row['capped_refund']],
        scope='real host-derived preparation/message/settlement candidates with replay regression and full settled-root check',
        limitations=phases['limitations'])
    output = args.output.resolve()
    assert not output.exists() and output != root and root not in output.parents
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(dict(transactions=30, call_counters=counters,
        capped_refund_transactions=report['capped_refund_transactions'], tx29_adapter_sha256=report['tx29_adapter_sha256'])))


if __name__ == '__main__':
    main()
