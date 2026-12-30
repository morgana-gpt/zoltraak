import copy
import json
from pathlib import Path

MAX = (1 << 64) - 1
EMPTY_HASH = [0x7bfad8045d85a470,0xe500b653ca82273b,0x927e7db2dcc703c0,0xc5d2460186f7233c]
SOFT = 'opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_depth_limit_soft_failure'
COMPLETE = 'opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_empty_code_complete_no_touch'
base = json.loads(Path('.local/call-depth-fixtures.json').read_text())
sources = json.loads(Path('.local/word-dsl-v2-call-empty.json').read_text())
declared = {source['name']: {word['name'] for word in source['inputs']} for source in sources}

# Full resource statements keep the discarded bits 160..255 of the target
# operand. Each account's original balance/metadata facts are explicit.
specs = [
    (0,0xF1,[21,22,23],1,1,[0,0,0,0]),
    (3,0xF1,[0,0,0],0,0,[0,0,0,0]),
    (2,0xF2,[18,0,0],1,0,[0,0,0,0]),
    (3,0xF2,[255,0,0],1,0,[0,0,0,0]),
    (6,0xF4,[257,0,0],1,0,[0,0,0,0]),
    (7,0xF4,[MAX,0,0],1,0,[0,0,0,0]),
    (4,0xFA,[17,1,0],1,0,[7,7,0,0]),
    (5,0xFA,[18,0,0],1,1,[0,0,0,0]),
]

def set_limbs(values, prefix, limbs):
    values.update({f'{prefix}_{i}': limb for i,limb in enumerate(limbs)})

def build(spec, failed_depth):
    base_index, opcode, address, exists, nonce, balance = spec
    case = copy.deepcopy(base[base_index])
    cold = case['cold']
    depth = 1024 if failed_depth else (1023 if case['parent_next_fault'] else 0)
    result = int(not failed_depth)
    target_word = [address[0],address[1],address[2] | (0xFEED << 32),MAX]
    account_state = balance + (EMPTY_HASH if exists else [0]*4) + [nonce,0,0,exists,MAX]
    for visit in case['visits']:
        name, values = visit['name'], visit['inputs']
        if 'source_opcode' in values: values['source_opcode'] = opcode
        if 'target_low' in values:
            values.update(target_low=address[0],target_middle=address[1],target_high=address[2])
        if 'prepare_' in name:
            values['code_word_3'] = (opcode << 56) | ((0x0C << 48) if case['parent_next_fault'] else 0)
            set_limbs(values,'target_word',target_word)
        if name.startswith('call_resolve_zero_value_'):
            visit['name'] = f'call_resolve_zero_value_{"cold" if cold else "warm"}_empty_code_no_touch'
            values.update(account_nonce=nonce,account_code_owner=0,account_exists=exists,balance_time=0)
            set_limbs(values,'account_balance',balance)
        if name == 'declare_account_fields_1':
            values.update(owner_low_0=address[0],owner_middle_0=address[1],owner_high_0=address[2],balance_final_time_0=9)
            for state in ['initial','final']:
                set_limbs(values,f'{state}_balance_0',balance)
                set_limbs(values,f'{state}_code_hash_0',EMPTY_HASH if exists else [0]*4)
                values.update({f'{state}_nonce_0':nonce,f'{state}_code_owner_0':0,
                               f'{state}_full_code_size_0':0,f'{state}_exists_0':exists})
        if name == 'declare_account_warmth_1':
            values.update(owner_low_0=address[0],owner_middle_0=address[1],owner_high_0=address[2])
        if name == 'declare_journal_1':
            set_limbs(values,'final_header_0',[address[0],address[1],address[2] | (14 << 32),9])
        if name == SOFT:
            values.update(executed_code_owner=0,executed_code_size=0,recipient_nonce=nonce,
                          recipient_code_owner=0,recipient_code_size_exists=exists<<32,parent_depth=depth)
            if not failed_depth: visit['name'] = COMPLETE
    resources = case['boundary']['resources']
    for side in ['sends','receives']:
        resources[side] = [message for message in resources[side] if message[:2] != [1,7]]
        for message in resources[side]:
            if message[:4] == [1,4,5,0x104]: message[5:] = [depth,0,0,0]
            if message[0] == 2: message[1] = opcode
            if message[:3] == [1,5,9]:
                message[8] = (opcode << 56) | ((0x0C << 48) if case['parent_next_fault'] else 0)
            argument_index = 5 if opcode in [0xF1,0xF2] else 4
            if message[:4] == [1,3,5,argument_index]: message[5:] = target_word
            if side == 'receives' and message[:4] == [1,3,5,0]:
                message[4:] = [8 if failed_depth else 10,result,0,0,0]
            if message[:4] == [101,4,16,3]:
                message[4:7] = address
                message[9:] = account_state + account_state
            if message[:4] == [101,4,14,3]: message[4:7] = address
    case.update(opcode=opcode,target_address=address,exists=exists,nonce=nonce,balance=balance,
                parent_depth=depth,parent_result=result,soft_failure=failed_depth)
    for visit in case['visits']:
        visit['inputs'] = {name:value for name,value in visit['inputs'].items() if name in declared[visit['name']]}
        missing = declared[visit['name']] - visit['inputs'].keys()
        assert not missing,(visit['name'],missing)
    return case

cases = [build(spec,False) for spec in specs]
cases += [build(specs[i],True) for i in [0,2,4,6]]
Path('.local/call-empty-fixtures.json').write_text(json.dumps(cases))
