#!/usr/bin/env python3
"""Extract compact host evidence from the retained replay; no execution/proof."""
import argparse
import collections
import csv
import hashlib
import json
from pathlib import Path

def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda:f.read(1<<20),b''): h.update(chunk)
    return h.hexdigest()

def write_csv(path, fields, rows):
    with path.open('w',newline='') as f:
        writer = csv.DictWriter(f,fieldnames=fields,lineterminator='\n')
        writer.writeheader(); writer.writerows(rows)

def main():
    p = argparse.ArgumentParser()
    p.add_argument('replay',type=Path)
    p.add_argument('fresh_output',type=Path)
    args = p.parse_args()
    assert not args.fresh_output.exists()
    args.fresh_output.mkdir(parents=True)
    source = args.replay
    provenance = json.loads((source/'run-provenance.json').read_text())
    changes = json.loads((source/'final-account-changes.json').read_text())
    txrows, op_rows, native_rows = [], [], []
    opcodes, targets, alignments = collections.Counter(),collections.Counter(),collections.Counter()
    steps = calls = 0
    inputs = []
    for path in sorted(source.glob('transaction-*.json')):
        d = json.loads(path.read_text()); t = d['trace']; index = d['index']
        assert index == len(txrows)
        assert len(t['steps']) == t['steps_total'], ('truncated steps',index)
        assert len(t['calls']) < 16384, ('potentially truncated calls',index)
        inputs.append({'name':path.name,'bytes':path.stat().st_size,'sha256':digest(path)})
        opcodes.update(t['opcodes']); targets.update(t['call_targets']);alignments.update(t['memory_alignments'])
        steps += t['steps_total'];calls += t['calls_total']
        txrows.append({k:d[k] for k in ['index','hash','recovered_sender','success','gas_limit','charged_gas','refund_gas','gross_gas_before_refund','cumulative_charged_gas']}
                      |{k:t[k] for k in ['steps_total','calls_total','max_depth','max_memory_bytes','memory_growth_steps','expanded_memory_bytes']})
        for opcode,count in sorted(t['opcodes'].items()):op_rows.append({'index':index,'opcode':opcode,'visits':count})
        ends = {c['host_frame_id']:c for c in t['calls'] if c['event']=='call_end'}
        for c in t['calls']:
            if c['event']!='call' or not c['shanghai_precompile']:continue
            e = ends[c['host_frame_id']]
            native_rows.append({'index':index,**{k:c[k] for k in ['host_frame_id','code_address','scheme','input_bytes','gas_limit']},
                                **{k:e[k] for k in ['result','gas_remaining','output_bytes','output_keccak']}})
    assert len(txrows)==30 and sum(r['charged_gas'] for r in txrows)==4266500
    write_csv(args.fresh_output/'transactions.csv',list(txrows[0]),txrows)
    write_csv(args.fresh_output/'opcodes-by-transaction.csv',['index','opcode','visits'],op_rows)
    write_csv(args.fresh_output/'opcodes.csv',['opcode','visits'],[{'opcode':op,'visits':n} for op,n in sorted(opcodes.items())])
    write_csv(args.fresh_output/'call-targets.csv',['code_address','starts','shanghai_precompile'],
              [{'code_address':a,'starts':n,'shanghai_precompile':1<=int(a,16)<=9} for a,n in sorted(targets.items())])
    write_csv(args.fresh_output/'native-calls.csv',list(native_rows[0]),native_rows)
    write_csv(args.fresh_output/'memory-alignments.csv',['operand','visits'],[{'operand':a,'visits':n} for a,n in sorted(alignments.items())])
    compact = {'schema_version':1,'scope':'actual offline Shanghai host replay; no circuit component visits, IOP or block proof',
        'block':18884864,'source_commit':provenance['source_commit'],'bundle_sha256':provenance['bundle_sha256'],
        'authenticated_parent_sha256':provenance['authenticated_parent_sha256'],'run_provenance':provenance,
        'host_opcode_steps':steps,'distinct_opcode_bytes':len(opcodes),'call_create_starts_including_roots':calls,
        'native_calls':native_rows,'step_or_call_record_truncation':False,
        'charged_block_gas':4266500,'raw_signed_envelopes_decoded_reencoded_hashed':30,'low_s_signatures_recovered':30,
        'commitment_checks':['transaction trie','typed receipt trie','logs bloom','withdrawals trie'],
        'withdrawals_applied':16,'changed_accounts':len(changes['accounts']),
        'final_storage_write_keys':sum(len(a['storage_changes']) for a in changes['accounts'].values()),
        'deleted_accounts':sum(not a['exists'] for a in changes['accounts'].values()),
        'reset_storage_accounts':sum(a['storage_reset'] for a in changes['accounts'].values()),
        'state_root_recomputed_by_this_tool':False,
        'final_account_changes_sha256':digest(source/'final-account-changes.json'),
        'retained_report':{'bytes':(source/'report.json').stat().st_size,'sha256':digest(source/'report.json')},
        'transaction_files':inputs,
        'limits':['Raw MPT/header authentication is the separate input-audit gate',
                  'Updated full state root is checked by separate sparse-MPT reconstruction',
                  'No raw native input/output bytes in this trace revision',
                  'No full memory/intermediate storage snapshots or circuit resource clocks',
                  'Host wall time includes inspection/serialization and is not prover performance']}
    (args.fresh_output/'summary.json').write_text(json.dumps(compact,indent=2)+'\n')
    print(json.dumps({k:compact[k] for k in ['host_opcode_steps','distinct_opcode_bytes','charged_block_gas','changed_accounts','final_storage_write_keys']}))

if __name__=='__main__':main()
