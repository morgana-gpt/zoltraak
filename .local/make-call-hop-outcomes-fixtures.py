import importlib.util
import json
from pathlib import Path

spec=importlib.util.spec_from_file_location('hop','.local/make-call-hop-fixtures.py')
hop=importlib.util.module_from_spec(spec)
spec.loader.exec_module(hop)
catalogue=json.loads(Path('.local/word-dsl-v2-call-hop-outcomes.json').read_text())
engine=json.loads(Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json').read_text())
catalogue += [s for s in engine if s['name'] in ['copy_resource_slice_done','copy_resource_resume']]
declared={s['name']:{word['name'] for word in s['inputs']} for s in catalogue}
NATIVE='call_resolve_delegated_zero_value_warm_native_destination_empty_code'
OOG='call_resolve_delegated_zero_value_account_access_gas_fault'


def is_owner(values,owner):
    return [values.get(f'owner_{part}_0') for part in ['low','middle','high']]==owner


def remove_destination_metadata(case,address):
    case['visits']=[v for v in case['visits'] if not(v['name']=='declare_account_fields_1' and is_owner(v['inputs'],address))]
    case['boundary']['resources']['sends']=[m for m in case['boundary']['resources']['sends'] if not(m[:4]==[101,4,16,3] and m[4:7]==address)]


def native(base_case,address):
    hop.B=address if isinstance(address,list) else [address,0,0]
    case=hop.build(base_case,False,'empty')
    for visit in case['visits']:
        if visit['name'].endswith('_ordinary_destination'): visit['name']=NATIVE
        if visit['name']=='declare_journal_head_anchor': visit['inputs']['final_frontier']=10
    remove_destination_metadata(case,hop.B)
    for message in case['boundary']['resources']['sends']:
        if message[0]==108: message[3]=10
    case.update(kind='native_success',native_address=hop.B.copy())
    return case


def access_fault(base_case,address,cold):
    hop.B=address
    case=hop.build(base_case,cold,'empty')
    visits=[]
    for visit in case['visits']:
        name,values=visit['name'],visit['inputs']
        if name.endswith('_ordinary_destination'):
            visit['name']=OOG
            values.update(parent_hot=values['parent_hot']-10001,was_warm=int(not cold))
        if 'empty_code_complete_no_touch' in name or name.endswith('depth_limit_soft_failure') or name in ['opcode_STOP_0x00_variant_1','shared_fault']:
            continue
        if name.startswith('declare_journal_'): continue
        if 'prepare_' in name:
            values['hot']-=10001
            if 'memory_gas' in values: values['memory_gas']-=10001
        if name.startswith('memory_') and 'gas' in values: values['gas']-=10001
        if name.endswith('_delegation_indicator'): values['parent_hot']-=10001
        if name=='declare_account_warmth_1' and is_owner(values,address): values['final_warm_0']=int(not cold)
        visits.append(visit)
    case['visits']=visits
    remove_destination_metadata(case,address)
    resources=case['boundary']['resources']
    for side in ['sends','receives']:
        resources[side]=[m for m in resources[side] if m[:4]!=[1,4,5,0x104] and m[0]!=108]
        for message in resources[side]:
            if message[0]==2 and side=='sends': message[7]-=10001
            if side=='receives' and message[:4]==[1,3,5,0]: message[4:]=[8,0,0,0,0]
            if message[:3]==[16,3,5]: message[3:]=[11,2,0,0,0,0]
    if case['first_cold']:
        case['visits'] += [dict(name='declare_journal_head_anchor',inputs=dict(run=3,initial_frontier=0,final_frontier=10,final_top=1,capacity=1,final_clock=100)),dict(name='declare_journal_anchor',inputs=dict(run=3,final_cursor=1,capacity=1,final_clock=100))]
        values=dict(run=3,cursor=0,capacity=1,final_clock=100,key_0=0,final_time_0=9)
        hop.limbs(values,'final_header_0',[hop.A[0],hop.A[1],hop.A[2]|(14<<32),9])
        hop.limbs(values,'final_key_0',[0]*4)
        hop.limbs(values,'final_previous_0',[0]*4)
        case['visits'].append(dict(name='declare_journal_1',inputs=values))
        resources['sends'].append([108,3,0,10,1,1,100])
    case.update(kind='access_gas_fault',actual_warm=int(not cold),remaining_gas=99 if not cold else 2599)
    return case

cases=[native(hop.empty[0],1),native(hop.empty[2],17),native(hop.empty[4],256),native(hop.empty[6],17),native(hop.empty[5],1),native(hop.empty[8],256),access_fault(hop.empty[0],[31,32,33],False),access_fault(hop.empty[6],[31,32,33],True),access_fault(hop.empty[0],[256,0,0],False)]
for case in cases:
    for visit in case['visits']:
        visit['inputs']={k:v for k,v in visit['inputs'].items() if k in declared[visit['name']]}
        missing=declared[visit['name']]-visit['inputs'].keys()
        assert not missing,(visit['name'],missing)
Path('.local/call-hop-outcomes-fixtures.json').write_text(json.dumps(cases))
upper_negative=native(hop.empty[0],[1,1,0])
for visit in upper_negative['visits']:
    visit['inputs']={k:v for k,v in visit['inputs'].items() if k in declared[visit['name']]}
Path('.local/call-hop-upper-native-negative.json').write_text(json.dumps(upper_negative))
