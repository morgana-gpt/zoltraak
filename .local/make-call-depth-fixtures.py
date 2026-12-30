import copy
import json
from pathlib import Path

SOFT = 'opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA_depth_limit_soft_failure'
COMMON = ['run', 'call_ticket', 'clock', 'source_opcode', 'parent_frame', 'parent_code',
          'parent_pc', 'parent_hot', 'parent_code_size', 'parent_dispatch',
          'storage_owner_low', 'storage_owner_middle', 'storage_owner_scope_flags',
          'storage_persistent_epoch', 'target_low', 'target_middle', 'target_high',
          'requested_gas', 'input_offset', 'input_length', 'output_offset', 'output_length']
METADATA = ['executed_code_owner', 'executed_code_size', 'recipient_nonce',
            'recipient_code_owner', 'recipient_code_size_exists', 'recipient_persistent_epoch']
base = json.loads(Path('.local/call-delegate-fixtures.json').read_text())
cases = []

for base_index in [0, 1, 4, 5]:
    for next_fault in [False, True]:
        original = copy.deepcopy(base[base_index])
        opcode, cold, grow = original['opcode'], original['cold'], original['grow']
        visits = []
        entry = next(visit['inputs'] for visit in original['visits']
                     if visit['name'].endswith('_entry_zero_value') or visit['name'] == 'opcode_DELEGATECALL_0xF4_entry')
        parent_dispatch = 65536 if next_fault else 0
        soft = {name: entry[name] for name in COMMON + METADATA}
        soft.update(parent_dispatch=parent_dispatch, parent_depth_time=0)
        for visit in original['visits']:
            name, inputs = visit['name'], visit['inputs']
            keep = ('prepare_' in name or name.startswith('call_resolve_zero_value_')
                    or name in ['declare_account_fields_1', 'declare_account_warmth_1', 'memory_grow']
                    or (cold and name.startswith('declare_journal_')))
            if not keep:
                continue
            if 'parent_dispatch' in inputs:
                inputs['parent_dispatch'] = parent_dispatch
            if 'prepare_' in name:
                inputs['code_word_3'] = (opcode << 56) | ((0x0C << 48) if next_fault else 0)
                if next_fault:
                    visit['name'] = name.rsplit('_', 1)[0] + '_completed_next_fault'
                    inputs['memory_gas'] = 10000 + (2600 if cold else 100)
            if name == 'declare_journal_head_anchor':
                inputs['final_frontier'] = 10
            visits.append(visit)
        if next_fault and not grow:
            inputs = dict(gas=10000 + (2600 if cold else 100), old_extent=0)
            for prefix in ['offset', 'count']:
                inputs.update({f'{prefix}_{index}': 0 for index in range(4)})
            visits.append(dict(name='memory_empty', inputs=inputs))
        visits.append(dict(name=SOFT, inputs=soft))
        resumed_hot = ((1 << 32) | (int(grow) << 43)) + (0 if next_fault else 10000)
        visits.append(dict(name='shared_fault' if next_fault else 'opcode_STOP_0x00_variant_1',
                           inputs=dict(run=3, frame=5, code=9, clock=11, pc=2,
                                       hot=resumed_hot, code_size=2)))
        resources = original['boundary']['resources']
        resources['sends'] = [message for message in resources['sends']
            if message[0] != 27 and message[:3] != [1, 5, 7]
            and message[:4] not in [[1, 4, 5, 0x33], [1, 4, 5, 0x34], [1, 4, 5, 0x103]]
            and (cold or message[0] != 108)]
        resources['receives'] = [message for message in resources['receives']
            if message[0] != 27 and message[:3] != [1, 5, 7]
            and message[:4] not in [[1, 4, 5, 0x33], [1, 4, 5, 0x34], [1, 4, 5, 0x103]]]
        for side in ['sends', 'receives']:
            for message in resources[side]:
                if message[:3] == [1, 5, 9]:
                    message[8] = (opcode << 56) | ((0x0C << 48) if next_fault else 0)
                if message[:4] == [1, 4, 5, 0x104]:
                    message[5:] = [1024, 0, 0, 0]
                    if side == 'receives':
                        message[4] = 10
                if message[:4] == [1, 3, 5, 0] and side == 'receives':
                    message[4] = 8
                    message[5:] = [0, 0, 0, 0]
                if message[:4] in [[1, 4, 5, 0x101], [1, 4, 5, 0x3D]] and side == 'receives':
                    message[4] = 9
                if message[:3] == [16, 3, 5]:
                    message[3] = 11
                    message[4] = 2 if next_fault else 0
                    message[5] = 0 if next_fault else 10000
                if message[0] == 108:
                    message[3] = 10
        cases.append(dict(opcode=opcode, cold=cold, memory_growth=grow, parent_next_fault=next_fault,
                          parent_depth=1024, parent_result=0, visits=visits,
                          boundary=dict(resources=resources, calls=[])))
Path('.local/call-depth-fixtures.json').write_text(json.dumps(cases))
