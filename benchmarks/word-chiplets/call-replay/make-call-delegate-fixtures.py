import copy
import json
from pathlib import Path

MAX = (1 << 64) - 1
CALLER = [41, 42, 43, 0]
VALUE = [7, 8, 9, 10]
PLAIN_OLD = 'opcode_STATICCALL_0xFA_prepare_'
PLAIN_NEW = 'opcode_family_DELEGATECALL_0xF4__STATICCALL_0xFA_prepare_'
ENV = 'opcode_family_ADDRESS_0x30__ORIGIN_0x32__CALLER_0x33__CALLVALUE_0x34__CALLDATASIZE_0x36__GASPRICE_0x3A__RETURNDATASIZE_0x3D__COINBASE_0x41__TIMESTAMP_0x42__NUMBER_0x43__PREVRANDAO_0x44__GASLIMIT_0x45__CHAINID_0x46__BASEFEE_0x48__BLOBBASEFEE_0x4A_variant_1'

def limbs(inputs, prefix, values):
    inputs.update({f'{prefix}_{index}': value for index, value in enumerate(values)})

def memory(namespace, owner, key, timestamp, values):
    return [1, namespace, owner, key, timestamp, *values]

optimistic = json.loads(Path('.local/call-prepare-fixtures.json').read_text())
next_fault = json.loads(Path('.local/call-next-fault-fixtures.json').read_text())
cases = copy.deepcopy(optimistic)
for case in cases:
    for visit in case['visits']:
        visit['name'] = visit['name'].replace(PLAIN_OLD, PLAIN_NEW)
    case['parent_next_fault'] = False
    case['delegate'] = False

for original, static, parent_fault in [(optimistic[3], 0, False),
                                       (optimistic[4], 1, False),
                                       (next_fault[3], 1, True)]:
    case = copy.deepcopy(original)
    case.update(opcode=0xF4, parent_static=static, child_epoch=MAX - 1,
                parent_next_fault=parent_fault, delegate=True)
    code = [0, 0, 0, (0x33 << 56) | (0x34 << 48)]
    extent = int(case['grow'])
    parent_hot = (0 if parent_fault else 9996) | (1 << 32) | (extent << 43)
    visits = []
    declaration = None
    for visit in case['visits']:
        name, inputs = visit['name'], visit['inputs']
        visit['name'] = name.replace(PLAIN_OLD, PLAIN_NEW)
        if 'source_opcode' in inputs:
            inputs['source_opcode'] = 0xF4
        if 'storage_owner_scope_flags' in inputs:
            inputs['storage_owner_scope_flags'] = 13 | (static << 32) | (9 << 33)
        if 'prepare_' in name:
            inputs['code_word_3'] = (0xF4 << 56) | ((0x0C << 48) if parent_fault else 0)
        if name.startswith('call_resolve_zero_value_'):
            inputs['account_code_size_exists'] = 3 | (1 << 32)
        if name.endswith('_entry_zero_value'):
            visit['name'] = 'opcode_DELEGATECALL_0xF4_entry'
            inputs.update(executed_code_size=3, recipient_code_size_exists=3 | (1 << 32),
                          parent_caller_low=41, parent_caller_middle=42, parent_caller_high=43,
                          parent_caller_time=0, parent_value_time=0, stack_limit=2)
            limbs(inputs, 'parent_call_value', VALUE)
            limbs(inputs, 'first_code', code)
        if name == 'declare_cold_frame_profile':
            declaration = inputs
            limbs(inputs, 'address_final_value', [11, 12, 13, 0])
            limbs(inputs, 'caller_final_value', CALLER)
            limbs(inputs, 'call_value_final_value', VALUE)
            limbs(inputs, 'storage_context_final_value', [11, 12, 13 | (static << 32) | (9 << 33), MAX - 1])
            inputs['caller_final_time'] = 11
            inputs['call_value_final_time'] = 12
            for field in ['parent_identity', 'parent_hot', 'parent_copy', 'refund']:
                inputs[f'{field}_final_time'] = 13
        if name == 'declare_scratch_anchor' and inputs['namespace'] == 3:
            inputs['word_limit'] = 2
            inputs['final_cursor'] = 2
        if name == 'opcode_STOP_0x00_variant_1' and inputs['frame'] == 100:
            inputs.update(clock=13, pc=3, hot=2996 | (2 << 32), code_size=3)
        if name == 'frame_call_return_success':
            inputs.update(clock=13, child_gas=2996)
        if name == 'copy_resource_slice_done':
            inputs.update(whole_ticket=13, clock=14)
        if name == 'copy_resource_resume':
            inputs.update(whole_ticket=13, completed_clock=14, hot=parent_hot)
        if name in ['opcode_STOP_0x00_variant_1', 'shared_fault'] and inputs.get('frame') == 5:
            inputs.update(clock=14, hot=parent_hot)
        if name == 'declare_account_fields_1':
            inputs['initial_full_code_size_0'] = 3
            inputs['final_full_code_size_0'] = 3
        visits.append(visit)
    assert declaration is not None
    # Real inherited-field opcodes, each writing a genuinely declared cell.
    getter_visits = []
    for index, (opcode, value) in enumerate([(0x33, CALLER), (0x34, VALUE)]):
        inputs = dict(run=3, frame=100, code=7, clock=11 + index, pc=1 + index,
                      hot=(3000 - 2 * index) | (index << 32), code_size=3,
                      destination_time=0, code_time=10 + index, field_time=10, source_opcode=opcode)
        limbs(inputs, 'code_word', code)
        limbs(inputs, 'stack_destination', [0] * 4)
        limbs(inputs, 'field_value', value)
        getter_visits.append(dict(name=ENV, inputs=inputs))
        provider = dict(run=3, owner=100, cursor=index, word_limit=2, final_clock=100,
                        namespace=3, key_0=index, final_time_0=11 + index)
        limbs(provider, 'final_value_0', value)
        visits.append(dict(name='declare_scratch_1', inputs=provider))
    position = next(index for index, visit in enumerate(visits)
                    if visit['name'] == 'opcode_STOP_0x00_variant_1' and visit['inputs']['frame'] == 100)
    visits[position:position] = getter_visits
    case['visits'] = visits
    resources = case['boundary']['resources']
    for side in ['sends', 'receives']:
        for message in resources[side]:
            if message[0] == 2:
                message[1] = 0xF4
            if message[:4] == [1, 4, 5, 0x102]:
                message[7] = 13 | (static << 32) | (9 << 33)
            if message[:3] == [1, 5, 9]:
                message[8] = (0xF4 << 56) | ((0x0C << 48) if parent_fault else 0)
            if message[:3] == [1, 5, 7]:
                message[5:] = code
                if side == 'receives':
                    message[4] = 12
            if message[:4] in [[1, 3, 5, 0], [1, 4, 5, 0x101], [1, 4, 5, 0x3D], [1, 4, 5, 0x103]] and side == 'receives':
                message[4] = 13
            if message[:3] == [16, 3, 5]:
                message[3] = 14
                message[5] = 0 if parent_fault else 9996
            if message[:4] == [101, 4, 16, 3]:
                message[19] = 3
                message[32] = 3
    resources['sends'].extend([memory(4, 5, 0x33, 0, CALLER), memory(4, 5, 0x34, 0, VALUE)])
    resources['receives'].extend([memory(4, 5, 0x33, 10, CALLER), memory(4, 5, 0x34, 10, VALUE)])
    cases.append(case)
Path('.local/call-delegate-fixtures.json').write_text(json.dumps(cases))
Path('.local/call-delegate-renamed-keys.json').write_text(json.dumps({PLAIN_OLD + suffix: PLAIN_NEW + suffix
    for suffix in ['within', 'grow', 'completed_next_fault']}, indent=2))
