#!/usr/bin/env python3
"""Actual preparation/touch traces with typed zero-start lifecycle histories."""
import argparse
import copy
import json
from pathlib import Path

MAX=(1<<64)-1
EMPTY=[0x7bfad8045d85a470,0xe500b653ca82273b,0x927e7db2dcc703c0,0xc5d2460186f7233c]
OLD_COMPLETE='opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_empty_code_complete_no_touch'
OLD_DEPTH='opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_depth_limit_soft_failure'
FIRST='opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_first_mark'
ALREADY='opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_already_marked'
DEPTH='opcode_family_CALL_0xF1__STATICCALL_0xFA_existing_empty_touch_depth_limit'
PUSH0='opcode_family_CODESIZE_0x38__PC_0x58__MSIZE_0x59__GAS_0x5A__PUSH0_0x5F_variant_1'

def limbs(values,prefix,payload):values.update({f'{prefix}_{i}':v for i,v in enumerate(payload)})
def mem(space,owner,key,time,payload):return [1,space,owner,key,time,*payload]
def visit(name,values):return dict(name=name,inputs=values)
def journal_row(index,kind,address,time):
    values=dict(run=3,cursor=index,capacity=1,final_clock=100,key_0=index,final_time_0=time)
    limbs(values,'final_header_0',[*address[:2],address[2]|(kind<<32),9])
    limbs(values,'final_key_0',[2 if kind==22 else 0,0,0,0]);limbs(values,'final_previous_0',[0]*4)
    return visit('declare_journal_1',values)

def make(base,kind):
    case=copy.deepcopy(base)
    static=kind=='static';depth=kind=='depth';rollback=kind=='rollback'
    op=0xfa if static else 0xf1
    address=case['target_address'];cold=case['cold'];top=int(cold)
    opcode_bytes=bytes([op,0x0c if rollback else 0])
    code=[0,0,0,int.from_bytes(opcode_bytes+bytes(6),'big')]
    kept=[];complete=None;prepare=None
    for v in case['visits']:
        name,x=v['name'],v['inputs']
        if name.startswith('declare_journal_'):continue
        if 'source_opcode' in x:x['source_opcode']=op
        if static and 'storage_owner_scope_flags' in x:x['storage_owner_scope_flags']|=1<<32
        if 'prepare_' in name:
            prepare=v;limbs(x,'code_word',code)
        if name.startswith('call_resolve_zero_value_'):
            v['name']=f'helper_family_CALL_0xF1__STATICCALL_0xFA_resolve_zero_value_{"cold" if cold else "warm"}_existing_empty_touch'
        if name=='declare_account_fields_1':
            for state in ['initial','final']:
                limbs(x,f'{state}_balance_0',[0]*4);limbs(x,f'{state}_code_hash_0',EMPTY)
                x.update({f'{state}_nonce_0':0,f'{state}_code_owner_0':0,f'{state}_full_code_size_0':0,f'{state}_exists_0':1})
        if name in [OLD_COMPLETE,OLD_DEPTH]:
            v['name']=DEPTH if depth else FIRST
            x.update(account_code_owner=0,account_persistent_epoch=MAX,marker_time=0,journal_frontier=10 if cold else 0,trail_top=top,journal_time=0)
            complete=v
        kept.append(v)
    assert prepare and complete
    case['visits']=kept
    for side in ['sends','receives']:
        case['boundary']['resources'][side]=[m for m in case['boundary']['resources'][side] if m[0]!=108]
        for m in case['boundary']['resources'][side]:
            if m[0]==2:m[1]=op
            if m[:3]==[1,5,9]:m[5:]=code
            if static and m[:4]==[1,4,5,0x102]:m[7]|=1<<32
            if m[:4]==[101,4,16,3]:
                state=[0]*4+EMPTY+[0,0,0,1,MAX]
                m[9:]=state+state
    marker_time=0 if depth else (11 if rollback else 10)
    lifecycle=dict(run=3,initial_clock=0,final_clock=100,transaction_scope=9,
        owner_low_0=address[0],owner_middle_0=address[1],owner_high_0=address[2])
    for marker in ['created','destroyed','empty_touch','sticky_ripemd_touch']:
        lifecycle[f'final_{marker}_0']=int(marker=='empty_touch' and not depth and not rollback)
        lifecycle[f'{marker}_final_time_0']=marker_time if marker=='empty_touch' else 0
    case['visits'].append(visit('declare_account_lifecycle_1',lifecycle))
    case['boundary']['resources']['sends'].append([101,4,22,3,*address,9,0,100])
    entries=[]
    if cold:entries.append(journal_row(0,14,address,9))
    if not depth:entries.append(journal_row(top,22,address,10))
    capacity=len(entries)
    if not rollback:
        if capacity:
            for row in entries:row['inputs']['capacity']=capacity
            case['visits'] += [visit('declare_journal_head_anchor',dict(run=3,initial_frontier=0,final_frontier=11,final_top=capacity,capacity=capacity,final_clock=100)),visit('declare_journal_anchor',dict(run=3,final_cursor=capacity,capacity=capacity,final_clock=100)),*entries]
            case['boundary']['resources']['sends'].append([108,3,0,11,capacity,capacity,100])
    else:
        root=dict(run=3,transaction_scope=9,root_frame=5,transaction_start_clock=1,transaction_final_clock=100,block_final_clock=100,rollback_mark=0,remaining_gas=0,return_owner=0,return_offset=0,return_length=0)
        case['visits'].append(visit('root_message_failure_begin',dict(root,halt_clock=11,previous_frontier=11,trail_top=capacity,status=2)))
        clock=11
        for index,undo_kind,event_time in [(top,22,10)]+([(0,14,9)] if cold else []):
            values=dict(run=3,clock=clock,trail_top=index+1,mark=0,rollback_frame=5,journal_time=event_time,current_time=event_time)
            limbs(values,'journal_header',[*address[:2],address[2]|(undo_kind<<32),9]);limbs(values,'journal_key',[2 if undo_kind==22 else 0,0,0,0]);limbs(values,'previous_value',[0]*4);limbs(values,'current_value',[1,0,0,0])
            case['visits'].append(visit('revert_word',values));clock+=1
            for space in [8,9,10]:
                case['boundary']['resources']['sends'].append(mem(space,3,index,0,[0]*4))
                case['boundary']['resources']['receives'].append(mem(space,3,index,clock-1,[0]*4))
        case['visits'].append(visit('revert_done',dict(run=3,clock=clock,trail_top=0,mark=0,rollback_frame=5)))
        case['visits'].append(visit('root_message_after_rollback',dict(root,status=2,rollback_clock=clock)))
        case['boundary']['resources']['sends'] += [[114,3,9,5,1,100,100,0],[21,3,0,0]]
        case['boundary']['resources']['receives']=[m for m in case['boundary']['resources']['receives'] if m[0]!=16]
        case['boundary']['resources']['receives'].append([116,3,9,5,1,100,100,clock,2,0,0,0,0,0,0])
        warmth=next(v['inputs'] for v in case['visits'] if v['name']=='declare_account_warmth_1')
        warmth['final_warm_0']=0;warmth['warm_final_time_0']=clock-1
    case.update(touch_kind=kind,target_address=address,opcode=op)
    return case

def repeat(base):
    case=make(base,'first')
    address=case['target_address']
    raw=bytes([0xf1]+[0x5f]*5+[0x73])+sum(address[i]<<(64*i) for i in range(3)).to_bytes(20,'big')+bytes([0x5f,0xf1,0])
    assert len(raw)==30
    padded=raw+bytes(2)
    code=[int.from_bytes(padded[24-8*i:32-8*i],'big') for i in range(4)]
    prepare=next(v for v in case['visits'] if 'prepare_' in v['name'])
    lookup=next(v for v in case['visits'] if 'resolve_zero_value_' in v['name'])
    complete=next(v for v in case['visits'] if v['name']==FIRST)
    initial_gas=prepare['inputs']['hot']&((1<<32)-1)
    after_first=initial_gas-100
    assert not case['cold'] and after_first==10000
    for v in [prepare,lookup,complete]:
        x=v['inputs']
        if 'code_size' in x:x['code_size']=30
        if 'parent_code_size' in x:x['parent_code_size']=30
        if 'parent_dispatch' in x:x['parent_dispatch']=0x5f
    limbs(prepare['inputs'],'code_word',code)
    case['visits']=[v for v in case['visits'] if v['name'] not in ['opcode_STOP_0x00_variant_1','declare_journal_head_anchor','declare_journal_anchor','declare_journal_1']]
    # Actual PUSH0 visits rebuild five zero arguments above the first result.
    old_destinations=[[MAX]*4,[0]*4,[MAX]*4,[0]*4,
        [address[0],address[1],address[2]|(0xFEED<<32),MAX]]
    for i,old in enumerate(old_destinations):
        values=dict(run=3,frame=5,code=9,clock=11+i,pc=2+i,hot=(after_first-2*i)|((1+i)<<32),code_size=30,source_opcode=0x5f,destination_time=8,code_time=8 if i==0 else 10+i)
        limbs(values,'code_word',code);limbs(values,'stack_destination',old)
        case['visits'].append(visit(PUSH0,values))
    values=dict(run=3,frame=5,code=9,clock=16,pc=7,hot=(after_first-10)|(6<<32),code_size=30,source_opcode=0x73,destination_time=8,first_time=15,second_time=0)
    limbs(values,'code_first',code);limbs(values,'code_second',[0]*4);limbs(values,'stack_destination',[3000,0,0,0])
    case['visits'].append(visit('opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_0',values))
    values=dict(run=3,frame=5,code=9,clock=17,pc=28,hot=(after_first-13)|(7<<32),code_size=30,source_opcode=0x5f,destination_time=0,code_time=16)
    limbs(values,'code_word',code);limbs(values,'stack_destination',[0]*4);case['visits'].append(visit(PUSH0,values))
    second_prepare=copy.deepcopy(prepare)
    x=second_prepare['inputs'];x.update(clock=18,pc=29,hot=(after_first-15)|(8<<32),storage_context_time=8,code_time=17)
    limbs(x,'requested_gas',[0]*4);limbs(x,'target_word',[*address,0]);limbs(x,'input_offset',[0]*4);limbs(x,'output_offset',[0]*4)
    x.update({f'argument_time_{i}':17-i for i in range(7)})
    second_lookup=copy.deepcopy(lookup)
    x=second_lookup['inputs'];x.update(call_ticket=18,clock=19,parent_pc=30,parent_hot=(after_first-15)|(2<<32),parent_dispatch=0,parent_code_size=30,requested_gas=0,metadata_time=9,balance_time=9,warm_time=9,return_descriptor_time=9,return_size_time=9)
    second_complete=copy.deepcopy(complete);second_complete['name']=ALREADY
    x=second_complete['inputs'];x.update(call_ticket=18,clock=20,parent_pc=30,parent_hot=(after_first-115)|(2<<32),parent_dispatch=0,parent_code_size=30,requested_gas=0,parent_depth_time=10,marker_time=10,journal_frontier=11,trail_top=1)
    case['visits'] += [second_prepare,second_lookup,second_complete,visit('opcode_STOP_0x00_variant_1',dict(run=3,frame=5,code=9,clock=21,pc=30,hot=(after_first-115)|(2<<32),code_size=30))]
    for v in case['visits']:
        x=v['inputs']
        if v['name']=='declare_account_fields_1':x.update(metadata_final_time_0=19,balance_final_time_0=19)
        if v['name']=='declare_account_warmth_1':x['warm_final_time_0']=19
        if v['name']=='declare_account_lifecycle_1':x['empty_touch_final_time_0']=20
    row=journal_row(0,22,address,10)
    case['visits'] += [visit('declare_journal_head_anchor',dict(run=3,initial_frontier=0,final_frontier=21,final_top=1,capacity=1,final_clock=100)),visit('declare_journal_anchor',dict(run=3,final_cursor=1,capacity=1,final_clock=100)),row]
    for side in ['sends','receives']:
        case['boundary']['resources'][side]=[m for m in case['boundary']['resources'][side] if m[0]!=108]
        for m in case['boundary']['resources'][side]:
            if m[0]==2:m[-1]=30
            if m[:3]==[1,5,9]:m[5:]=code;m[4]=0 if side=='sends' else 18
            if side=='receives':
                if m[:4]==[1,4,5,0x102]:m[4]=18
                if m[:4] in [[1,4,5,0x101],[1,4,5,0x3d]]:m[4]=19
                if m[:4]==[1,4,5,0x104]:m[4]=20
                if m[:3]==[1,3,5]:
                    key=m[3]
                    m[4]=10 if key==0 else 20 if key==1 else 18
                    m[5:]=[1,0,0,0] if key in [0,1] else ([*address,0] if key==6 else [0]*4)
                if m[0]==16:m[3]=21;m[5]=after_first-115
    case['boundary']['resources']['sends'] += [[108,3,0,21,1,1,100],mem(3,5,7,0,[0]*4)]
    case['boundary']['resources']['receives'].append(mem(3,5,7,18,[0]*4))
    case['touch_kind']='repeated'
    return case

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('old_empty_fixtures',type=Path)
    parser.add_argument('source_json',type=Path)
    parser.add_argument('output',type=Path)
    args=parser.parse_args()
    base=json.loads(args.old_empty_fixtures.read_text())
    cases=[make(base[0],'first'),make(base[4],'static'),make(base[8],'depth'),repeat(base[0]),make(base[1],'rollback')]
    declared={v['name']:{w['name'] for w in v['inputs']} for v in json.loads(args.source_json.read_text())}
    for case in cases:
        for v in case['visits']:
            assert v['name'] in declared,v['name']
            v['inputs']={k:x for k,x in v['inputs'].items() if k in declared[v['name']]}
            missing=declared[v['name']]-v['inputs'].keys()
            assert not missing,(case['touch_kind'],v['name'],missing)
    args.output.write_text(json.dumps(cases,separators=(',',':'))+'\n')

if __name__=='__main__':main()
