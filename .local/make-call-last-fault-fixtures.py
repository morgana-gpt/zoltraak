import copy
import json
from pathlib import Path

MAX = (1 << 64) - 1
cases = []

def limbs(inputs, prefix, values):
    inputs.update({f'{prefix}_{index}': limb for index, limb in enumerate(values)})

def memory(namespace, owner, index, timestamp, values):
    return [1, namespace, owner, index, timestamp, *values]

for index, value in enumerate([[1, 0, 0, 0], [0, 0, 0, 1 << 63], [7, 7, 7, 7], [MAX] * 4]):
    run, frame, code = 1000 + index, 100 + index, 9
    height = 1024 if index == 3 else 7
    scope = (1 << 31) - 1 if index == 3 else 9
    context = [11, 12, 13 | (1 << 32) | (scope << 33), MAX - 1]
    hot = 10000 | (height << 32)
    inputs = dict(run=run, frame=frame, code=code, clock=5, pc=1, hot=hot, code_size=1,
                  storage_owner_low=context[0], storage_owner_middle=context[1],
                  storage_owner_scope_flags=context[2], storage_persistent_epoch=context[3],
                  value_time=0, context_time=0)
    limbs(inputs, 'call_value', value)
    visits = [dict(name='opcode_CALL_0xF1_static_value_fault', inputs=inputs),
              dict(name='shared_fault', inputs=dict(run=run, frame=frame, code=code, clock=6,
                   pc=1, hot=height << 32, code_size=1))]
    sends = [[2, 0xF1, run, 5, frame, code, 1, hot, 1],
             memory(3, frame, height - 3, 0, value), memory(4, frame, 0x102, 0, context)]
    receives = [[16, run, frame, 6, 2, 0, 0, 0, 0],
                memory(3, frame, height - 3, 5, value), memory(4, frame, 0x102, 5, context)]
    cases.append(dict(reason='static_value', visits=visits,
                      boundary=dict(resources=dict(sends=sends, receives=receives), calls=[])))

base = json.loads(Path('.local/call-prepare-fixtures.json').read_text())
for index, (base_index, warm, gas) in enumerate([(0, 1, 99), (1, 0, 2599), (3, 1, 0), (4, 0, 2599)]):
    original = base[base_index]
    opcode, grow = original['opcode'], original['grow']
    prep = copy.deepcopy(original['visits'][0])
    pd = prep['inputs']
    run, frame, code, scope, owner = 1100 + index, 200 + index, 300 + index, 20 + index, 500 + index
    count = 6 if opcode == 0xFA else 7
    initial_gas = gas + (3 if grow else 0)
    context = [11, 12, 13 | (scope << 33), MAX - 1]
    pd.update(run=run, frame=frame, code=code, hot=initial_gas | (count << 32),
              storage_owner_scope_flags=context[2], target_word_0=owner)
    if grow:
        pd['memory_gas'] = gas
    target = [owner, 22, 23]
    fault = dict(run=run, call_ticket=8, clock=9, source_opcode=opcode,
                 parent_frame=frame, parent_code=code, parent_pc=2,
                 parent_hot=gas | (1 << 32) | (int(grow) << 43), parent_code_size=2,
                 parent_dispatch=0, storage_owner_low=context[0], storage_owner_middle=context[1],
                 storage_owner_scope_flags=context[2], storage_persistent_epoch=context[3],
                 target_low=owner, target_middle=22, target_high=23, requested_gas=3000,
                 input_offset=0, input_length=32 if grow else 0, output_offset=0, output_length=0,
                 was_warm=warm, warm_time=0)
    provider = dict(run=run, initial_clock=0, final_clock=100, transaction_scope=scope,
                    owner_low_0=owner, owner_middle_0=22, owner_high_0=23,
                    initial_warm_0=warm, final_warm_0=warm, warm_final_time_0=9)
    visits = [prep, dict(name='call_resolve_zero_value_account_access_gas_fault', inputs=fault),
              dict(name='declare_account_warmth_1', inputs=provider)]
    if grow:
        helper = dict(gas=initial_gas, old_extent=0)
        limbs(helper, 'offset', [0] * 4)
        limbs(helper, 'count', [32, 0, 0, 0])
        visits.append(dict(name='memory_grow', inputs=helper))
    code_word = [pd[f'code_word_{limb}'] for limb in range(4)]
    sends = [[2, opcode, run, 8, frame, code, 1, pd['hot'], 2],
             [101, 4, 14, run, *target, scope, 0, 100, warm],
             memory(4, frame, 0x102, 0, context), memory(5, code, 0, 0, code_word)]
    receives = [[16, run, frame, 10, 2, 0, 0, 0, 0],
                memory(4, frame, 0x102, 8, context), memory(5, code, 0, 8, code_word)]
    arguments = [[pd[f'requested_gas_{limb}'] for limb in range(4)],
                 [pd[f'target_word_{limb}'] for limb in range(4)]]
    if count == 7:
        arguments.append([0] * 4)
    arguments += [[pd[f'input_offset_{limb}'] for limb in range(4)],
                  [32 if grow else 0, 0, 0, 0],
                  [pd[f'output_offset_{limb}'] for limb in range(4)], [0] * 4]
    for position, value in enumerate(arguments):
        key = count - 1 - position
        sends.append(memory(3, frame, key, 0, value))
        receives.append(memory(3, frame, key, 8, [0] * 4 if key == 0 else value))
    cases.append(dict(reason='access_gas', was_warm=warm, memory_growth=grow,
                      visits=visits, boundary=dict(resources=dict(sends=sends, receives=receives), calls=[])))

Path('.local/call-last-fault-fixtures.json').write_text(json.dumps(cases))
