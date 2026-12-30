import copy
import json
from pathlib import Path

MAX=(1<<64)-1
A=[21,22,23]
B=[31,32,33]
C=[41,42,43]
ORIGINAL_CODE=99
DIGEST=[11,12,13,14]
base=json.loads(Path('.local/call-delegate-fixtures.json').read_text())
empty=json.loads(Path('.local/call-empty-fixtures.json').read_text())
catalogue=json.loads(Path('.local/word-dsl-v2-call-hop.json').read_text())
engine=json.loads(Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json').read_text())
catalogue += [s for s in engine if s['name'] in ['copy_resource_slice_done','copy_resource_resume']]
declared={s['name']:{word['name'] for word in s['inputs']} for s in catalogue}


def limbs(values,prefix,words):
    values.update({f'{prefix}_{i}':v for i,v in enumerate(words)})


def code_words(data):
    result=[0]*4
    for i,value in enumerate(data): result[3-i//8] |= value << (8*(7-i%8))
    return result


def designation(address):
    return bytes([0xef,1,0]) + sum(address[i] << (64*i) for i in range(3)).to_bytes(20,'big')


def digest_words(data):
    # Independent fixture-only Keccak-256; the proof still keeps its real
    # accelerator receipt explicit. This is not a circuit/host predicate.
    rotations=[0,1,62,28,27,36,44,6,55,20,3,10,43,25,39,41,45,15,21,8,18,2,61,56,14]
    constants=[0x1,0x8082,0x800000000000808A,0x8000000080008000,0x808B,0x80000001,
        0x8000000080008081,0x8000000000008009,0x8A,0x88,0x80008009,0x8000000A,
        0x8000808B,0x800000000000008B,0x8000000000008089,0x8000000000008003,
        0x8000000000008002,0x8000000000000080,0x800A,0x800000008000000A,
        0x8000000080008081,0x8000000000008080,0x80000001,0x8000000080008008]
    rotate=lambda value,n:((value<<n)|(value>>(64-n)))&MAX if n else value
    padded=bytearray(data)
    padded.append(1)
    padded.extend(bytes((-len(padded))%136))
    padded[-1]|=0x80
    state=[0]*25
    for offset in range(0,len(padded),136):
        block=padded[offset:offset+136]
        for i in range(17): state[i]^=int.from_bytes(block[8*i:8*i+8],'little')
        for constant in constants:
            columns=[state[x]^state[x+5]^state[x+10]^state[x+15]^state[x+20] for x in range(5)]
            theta=[columns[(x-1)%5]^rotate(columns[(x+1)%5],1) for x in range(5)]
            state=[value^theta[i%5] for i,value in enumerate(state)]
            moved=[0]*25
            for y in range(5):
                for x in range(5): moved[y+5*((2*x+3*y)%5)]=rotate(state[x+5*y],rotations[x+5*y])
            state=[moved[x+5*y]^((~moved[(x+1)%5+5*y])&moved[(x+2)%5+5*y]) for y in range(5) for x in range(5)]
            state[0]^=constant
    digest=b''.join(value.to_bytes(8,'little') for value in state)[:32]
    if not data: assert digest.hex()=='c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470'
    value=int.from_bytes(digest,'big')
    return [(value>>(64*i))&MAX for i in range(4)]


def account_fact(owner,nonce,code_owner,code_size,epoch,code_hash):
    state=[0]*4+code_hash+[nonce,code_owner,code_size,1,epoch]
    return [101,4,16,3,*owner,0,100,*state,*state]


def warm_fact(owner,cold): return [101,4,14,3,*owner,9,0,100,int(not cold)]


def shift_post_entry(values):
    for key,value in list(values.items()):
        if isinstance(value,int) and 10<=value<100 and (key in ['clock','ticket','whole_ticket','completed_clock','rollback_clock','journal_frontier','previous_frontier','final_frontier'] or key.endswith('_time') or '_time_' in key):
            values[key]=value+1


def provider(owner,nonce,code_owner,code_size,epoch,final_time,code_hash):
    values=dict(run=3,initial_clock=0,final_clock=100,owner_low_0=owner[0],owner_middle_0=owner[1],owner_high_0=owner[2],balance_final_time_0=0,hash_final_time_0=0,metadata_final_time_0=final_time)
    for state in ['initial','final']:
        limbs(values,f'{state}_balance_0',[0]*4)
        limbs(values,f'{state}_code_hash_0',code_hash)
        values.update({f'{state}_nonce_0':nonce,f'{state}_code_owner_0':code_owner,f'{state}_full_code_size_0':code_size,f'{state}_exists_0':1,f'{state}_persistent_epoch_0':epoch})
    return dict(name='declare_account_fields_1',inputs=values)


def warm_provider(owner,cold,final_time):
    return dict(name='declare_account_warmth_1',inputs=dict(run=3,initial_clock=0,final_clock=100,transaction_scope=9,owner_low_0=owner[0],owner_middle_0=owner[1],owner_high_0=owner[2],initial_warm_0=int(not cold),final_warm_0=1,warm_final_time_0=final_time))


def loader(owner,delegate,self_case):
    words=code_words(designation(delegate))
    digest=digest_words(designation(delegate))
    common=dict(run=3,client_ticket=97,code_size=23,handle=owner)
    scan=dict(common,clock=4,index=0,remaining=23,initial_skip=0,rom_final_time=11 if self_case else 5,bitmap_final_time=0)
    limbs(scan,'code_word',words)
    limbs(scan,'scan_countdown',[0]*4)
    done=dict(common,clock=5,final_index=1,final_skip=0,first_time=0,property_final_time=9,tail_final_time=0,tail_next_final_time=0,mode=0)
    limbs(done,'first_word',words)
    complete=dict(common,clock=7,hash_ticket=6,manifest_final_time=0)
    limbs(complete,'digest',digest)
    return [dict(name='code_load_direct',inputs=dict(common,clock=4)),dict(name='code_scan_direct_partial',inputs=scan),dict(name='code_scan_done',inputs=done),dict(name='code_load_hash_complete',inputs=complete)]


def build(base_case,second_cold,kind):
    case=copy.deepcopy(base_case)
    first_cold=case['cold']
    self_case=kind=='self'
    child_fault=kind in ['self','chain']
    delegate=A if self_case else B
    selected_owner=ORIGINAL_CODE if self_case else (0 if kind=='empty' else 7)
    selected_size=23 if child_fault else (0 if kind=='empty' else (3 if case.get('delegate') else 1))
    selected_epoch=MAX if self_case else MAX-2
    price2=2600 if second_cold else 100
    cold_count=int(first_cold)+int(second_cold)
    has_child=kind!='empty' and not case.get('soft_failure',False)
    original_digest=digest_words(designation(delegate))
    if self_case:
        selected_digest=original_digest
    elif kind=='chain':
        selected_digest=digest_words(designation(C))
    elif kind=='empty':
        selected_digest=digest_words(b'')
    else:
        old_entry=next(visit['inputs'] for visit in case['visits'] if 'executed_code_owner' in visit['inputs'])
        selected_bytes=sum(old_entry[f'first_code_{i}']<<(64*i) for i in range(4)).to_bytes(32,'big')[:selected_size]
        selected_digest=digest_words(selected_bytes)
    original_lookup=next(v['inputs'] for v in case['visits'] if v['name'].startswith('call_resolve_zero_value_'))
    first={k:v for k,v in original_lookup.items() if k in ['run','call_ticket','clock','source_opcode','parent_frame','parent_code','parent_pc','parent_hot','parent_code_size','parent_dispatch','storage_owner_low','storage_owner_middle','storage_owner_scope_flags','storage_persistent_epoch','target_low','target_middle','target_high','requested_gas','input_offset','input_length','output_offset','output_length','metadata_time','property_time','warm_time','old_return_owner','old_return_offset','old_return_length','old_return_size','return_descriptor_time','return_size_time','journal_frontier','trail_top','journal_time']}
    first.update(parent_hot=first['parent_hot']+price2,recipient_nonce=1,recipient_code_owner=ORIGINAL_CODE,recipient_persistent_epoch=MAX,delegate_low=delegate[0],delegate_middle=delegate[1],delegate_high=delegate[2],property_time=0,target_low=A[0],target_middle=A[1],target_high=A[2])
    second={k:v for k,v in first.items() if k not in ['metadata_time','property_time','warm_time','old_return_owner','old_return_offset','old_return_length','old_return_size','return_descriptor_time','return_size_time','journal_frontier','trail_top','journal_time']}
    second.update(clock=10,parent_hot=first['parent_hot']-(2600 if first_cold else 100),delegate_nonce=1,delegate_code_owner=selected_owner,delegate_code_size_exists=selected_size|(1<<32),delegate_persistent_epoch=selected_epoch,metadata_time=9 if self_case else 0,warm_time=9 if self_case else 0)
    if second_cold: second.update(journal_frontier=10 if first_cold else 0,trail_top=int(first_cold),journal_time=0)
    visits=[]
    for visit in case['visits']:
        name,values=visit['name'],visit['inputs']
        if name.startswith('call_resolve_zero_value_'):
            visits += [dict(name=f'call_resolve_zero_value_{"cold" if first_cold else "warm"}_delegation_indicator',inputs=first),dict(name=f'call_resolve_delegated_zero_value_{"cold" if second_cold else "warm"}_ordinary_destination',inputs=second)]
            continue
        if name in ['declare_account_fields_1','declare_account_warmth_1'] or name.startswith('declare_journal_'):
            continue
        if 'prepare_' in name:
            values['hot']+=price2
            if 'memory_gas' in values: values['memory_gas']+=price2
            limbs(values,'target_word',[A[0],A[1],A[2]|(0xFEED<<32),MAX])
        if name.startswith('memory_') and 'gas' in values: values['gas']+=price2
        shift_post_entry(values)
        if 'target_low' in values: values.update(target_low=A[0],target_middle=A[1],target_high=A[2])
        if 'executed_code_owner' in values:
            values.update(executed_code_owner=selected_owner,executed_code_size=selected_size,recipient_nonce=1,recipient_code_owner=ORIGINAL_CODE,recipient_code_size_exists=23|(1<<32),recipient_persistent_epoch=MAX)
            if 'journal_frontier' in values: values.update(journal_frontier=11 if second_cold else (10 if first_cold else 0),trail_top=cold_count)
            if self_case:
                values['code_time']=5
                limbs(values,'first_code',code_words(designation(A)))
            elif kind=='chain': limbs(values,'first_code',code_words(designation(C)))
        if has_child and values.get('frame')==100:
            values['code']=selected_owner
            values['code_size']=selected_size
        if name=='declare_cold_frame_profile':
            values['parent_copy_final_value_2']=cold_count
        if 'rollback_mark' in values: values['rollback_mark']=cold_count
        if 'trail_top' in values: values['trail_top']=cold_count
        if name=='revert_done': values['mark']=cold_count
        visits.append(visit)
    visits += [provider(A,1,ORIGINAL_CODE,23,MAX,10 if self_case else 9,original_digest),warm_provider(A,first_cold,10 if self_case else 9)]
    if not self_case: visits += [provider(delegate,1,selected_owner,selected_size,selected_epoch,10,selected_digest),warm_provider(delegate,second_cold,10)]
    resources=case['boundary']['resources']
    for side in ['sends','receives']:
        resources[side]=[m for m in resources[side] if m[0] not in [27,108] and m[:2]!=[1,7] and m[:2]!=[101,4] and not(self_case and m[:3]==[1,5,7])]
        for message in resources[side]:
            if message[:3]==[1,5,7] and kind=='chain': message[5:]=code_words(designation(C))
            if message[0]==2 and side=='sends': message[7]+=price2
            target_index=5 if case['opcode'] in [0xF1,0xF2] else 4
            if message[:4]==[1,3,5,target_index]: message[5:]=[A[0],A[1],A[2]|(0xFEED<<32),MAX]
            if message[0]==1 and len(message)==9 and message[4]>=10: message[4]+=1
            if message[:3]==[16,3,5]: message[3]+=1
    resources['sends'] += [account_fact(A,1,ORIGINAL_CODE,23,MAX,original_digest),warm_fact(A,first_cold)]
    if not self_case: resources['sends'] += [account_fact(delegate,1,selected_owner,selected_size,selected_epoch,selected_digest),warm_fact(delegate,second_cold)]
    if cold_count or has_child:
        old_head=next((v['inputs'] for v in base_case['visits'] if v['name']=='declare_journal_head_anchor'),None)
        frontier=(old_head['final_frontier']+1 if old_head else 11)
        visits += [dict(name='declare_journal_head_anchor',inputs=dict(run=3,initial_frontier=0,final_frontier=frontier,final_top=cold_count,capacity=cold_count,final_clock=100)),dict(name='declare_journal_anchor',inputs=dict(run=3,final_cursor=cold_count,capacity=cold_count,final_clock=100))]
        resources['sends'].append([108,3,0,frontier,cold_count,cold_count,100])
        row=0
        for address,clock,cold in [(A,9,first_cold),(delegate,10,second_cold)]:
            if not cold: continue
            values=dict(run=3,cursor=row,capacity=cold_count,final_clock=100,key_0=row,final_time_0=clock)
            limbs(values,'final_header_0',[address[0],address[1],address[2]|(14<<32),9])
            limbs(values,'final_key_0',[0]*4)
            limbs(values,'final_previous_0',[0]*4)
            visits.append(dict(name='declare_journal_1',inputs=values)); row+=1
    visits=loader(ORIGINAL_CODE,delegate,self_case)+visits
    resources['sends'] += [[36,3,97,4,23,0,0,0],[27,ORIGINAL_CODE],[34,3,6,7,*original_digest,5,ORIGINAL_CODE]]
    resources['receives'] += [[27,101 if has_child else 100],[32,3,6,6,5,ORIGINAL_CODE,0,23],[40,3,97,7,ORIGINAL_CODE,23,*original_digest]]
    cap_case=(kind=='ordinary' and case['opcode']==0xF1 and not first_cold)
    if cap_case:
        forwarded=10000-10000//64
        retained=10000-forwarded
        for visit in visits:
            values=visit['inputs']
            if 'requested_gas' in values: values['requested_gas']=(1<<33)-1
            if 'prepare_' in visit['name']: limbs(values,'requested_gas',[MAX]*4)
            if values.get('frame')==100 and 'hot' in values:
                values['hot']=(values['hot']&~((1<<32)-1))|forwarded
            if visit['name']=='frame_call_return_success':
                values['child_gas']=forwarded
                values['parent_hot']=(values['parent_hot']&~((1<<32)-1))|retained
            if visit['name']=='declare_cold_frame_profile':
                value=values['parent_hot_final_value_0']
                values['parent_hot_final_value_0']=(value&~((1<<32)-1))|retained
        for side in ['sends','receives']:
            for message in resources[side]:
                if message[:4]==[1,3,5,6]: message[5:]=[MAX]*4
    for visit in visits:
        visit['inputs']={k:v for k,v in visit['inputs'].items() if k in declared[visit['name']]}
        missing=declared[visit['name']]-visit['inputs'].keys()
        assert not missing,(visit['name'],missing)
    case.update(kind=kind,first_cold=first_cold,second_cold=second_cold,selected_owner=selected_owner,selected_size=selected_size,delegate_address=delegate,cap_case=cap_case,visits=visits)
    return case

cases=[build(base[0],False,'ordinary'),build(base[1],True,'ordinary'),build(base[3],True,'ordinary'),build(base[6],False,'ordinary'),build(base[7],False,'ordinary'),build(base[2],False,'self'),build(base[2],True,'chain'),build(empty[0],False,'empty'),build(empty[6],True,'empty'),build(empty[8],False,'empty')]
Path('.local/call-hop-fixtures.json').write_text(json.dumps(cases))
