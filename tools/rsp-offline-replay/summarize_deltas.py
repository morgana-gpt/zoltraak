#!/usr/bin/env python3
"""Check the delta/native-byte replay against the accepted full-step replay."""
import argparse
import json
from pathlib import Path
from summarize import digest

FINAL_SHA = 'ee0ad6ec670b3f2fe61f0b1626039d98727198eafd50bfbb397c47f94f4eea9f'
PUBLIC_FIELDS = ['index','hash','recovered_sender','nonce','gas_limit','max_fee_per_gas',
    'max_priority_fee_per_gas','success','halt','charged_gas','cumulative_charged_gas',
    'refund_gas','unused_limit_minus_charged_gas','gross_gas_before_refund','output','logs','receipt_2718']
TRACE_FIELDS = ['opcodes','opcode_depths','call_targets','memory_alignments','calls_total',
    'max_depth','max_memory_bytes','memory_growth_steps','expanded_memory_bytes','steps_total']

def main():
    p=argparse.ArgumentParser()
    p.add_argument('accepted_full_steps',type=Path)
    p.add_argument('delta_replay',type=Path)
    p.add_argument('fresh_output',type=Path)
    args=p.parse_args()
    assert not args.fresh_output.exists()
    old,new=args.accepted_full_steps,args.delta_replay
    assert digest(new/'final-account-changes.json')==digest(old/'final-account-changes.json')==FINAL_SHA
    before=json.loads((old/'run-provenance.json').read_text())
    after=json.loads((new/'run-provenance.json').read_text())
    assert before['source_commit']=='4e736dd973c4f780dc30dec723a01367eb853b2d'
    assert after['source_commit']=='5fdf0a3f2a8f11dae50384b67522c88264f2376e'
    assert before['bundle_sha256']==after['bundle_sha256']
    assert before['authenticated_parent_sha256']==after['authenticated_parent_sha256']
    native=[]; deltas=[];txs=[];steps=gas=0
    for index in range(30):
        name=f'transaction-{index:02}.json'
        a=json.loads((old/name).read_text());b=json.loads((new/name).read_text())
        for key in PUBLIC_FIELDS:assert a[key]==b[key],(index,key)
        for key in TRACE_FIELDS:assert a['trace'][key]==b['trace'][key],(index,key)
        assert not b['trace']['steps']
        steps+=b['trace']['steps_total'];gas+=b['charged_gas']
        path=new/f'state-delta-{index:02}.json';d=json.loads(path.read_text())
        assert d['schema_version']==1 and d['transaction_index']==index and d['transaction_hash']==b['hash']
        assert d['bundle_sha256']==after['bundle_sha256']
        assert all(row['exists'] or not row['storage_changes'] for row in d['accounts'].values())
        deltas.append({'transaction_index':index,'transaction_hash':b['hash'],'name':path.name,
            'bytes':path.stat().st_size,'sha256':digest(path),'accounts':len(d['accounts']),
            'storage_write_keys':sum(len(x['storage_changes']) for x in d['accounts'].values()),
            'storage_resets':sum(x['storage_reset'] for x in d['accounts'].values()),
            'deletions':sum(not x['exists'] for x in d['accounts'].values())})
        txs.append({'name':name,'sha256':digest(new/name),'accepted_step_file_sha256':digest(old/name)})
        ends={c['host_frame_id']:c for c in b['trace']['calls'] if c['event']=='call_end'}
        for call in b['trace']['calls']:
            if call['event']!='call' or not call['shanghai_precompile']:continue
            end=ends[call['host_frame_id']]
            assert not call['native_input_truncated'] and not end['native_output_truncated']
            assert len(bytes.fromhex(call['native_input'][2:]))==call['input_bytes']
            assert len(bytes.fromhex(end['native_output'][2:]))==end['output_bytes']
            native.append({'transaction_index':index,'transaction_hash':b['hash'],
                'host_frame_id':call['host_frame_id'],'parent_host_frame_id':call['parent_host_frame_id'],
                'code_address':call['code_address'],'caller':call['caller'],'scheme':call['scheme'],
                'gas_limit':call['gas_limit'],'input':call['native_input'],'output':end['native_output'],
                'result':end['result'],'gas_remaining':end['gas_remaining'],'output_keccak':end['output_keccak']})
    assert gas==4266500 and steps==288527 and len(native)==2
    assert [n['transaction_index'] for n in native]==[16,22]
    args.fresh_output.mkdir(parents=True)
    report={'schema_version':1,'scope':'host replay instrumentation; no component witness/IOP/block proof',
        'source_commit':after['source_commit'],'run_provenance':after,
        'all_30_public_transaction_fields_exact_vs_accepted_replay':True,
        'all_30_aggregate_trace_fields_exact_vs_accepted_replay':True,
        'raw_final_change_file_exact_vs_accepted_replay':True,'final_account_changes_sha256':FINAL_SHA,
        'charged_block_gas':gas,'host_opcode_steps':steps,'steps_recorded_in_this_replay':0,
        'native_receipts':len(native),'native_byte_truncation':False,
        'state_deltas':deltas,'transaction_files':txs,
        'withdrawals_are_after_all_transaction_deltas':True,
        'prefix_roots_reconstructed_by_this_tool':False,
        'note':'Original full-step v2 evidence is immutable. Per-tx deltas include real prelude/execution/fees; prefix MPT reconstruction is separate.'}
    (args.fresh_output/'summary.json').write_text(json.dumps(report,indent=2)+'\n')
    (args.fresh_output/'native-receipts.json').write_text(json.dumps(native,indent=2)+'\n')
    print(json.dumps({'transaction_deltas':len(deltas),'native_receipts':len(native),'gas':gas,'all_compared_fields_exact':True}))

if __name__=='__main__':main()
