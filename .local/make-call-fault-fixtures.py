import json
from pathlib import Path

PREFIX = 'opcode_family_CALL_0xF1__CALLCODE_0xF2__DELEGATECALL_0xF4__STATICCALL_0xFA'
MAX = (1 << 64) - 1
cases = []

def limbs(inputs, prefix, value):
    inputs.update({f'{prefix}_{index}': limb for index, limb in enumerate(value)})

def memory(frame, index, timestamp, value):
    return [1, 3, frame, index, timestamp, *value]

def quote(name, gas, extent, offset, length):
    inputs = dict(gas=gas, old_extent=extent)
    limbs(inputs, 'offset', offset)
    limbs(inputs, 'count', length)
    return dict(name='memory_quote_' + name, inputs=inputs)

for opcode in [0xF1, 0xF2, 0xF4, 0xFA]:
    required = 7 if opcode in [0xF1, 0xF2] else 6
    for reason in ['underflow_zero', 'underflow_edge', 'too_tall', 'height_max',
                   'output_unfunded', 'output_geometry', 'input_unfunded', 'input_geometry']:
        frame = 100 + len(cases)
        run = 1000 + len(cases)
        height = {'underflow_zero': 0, 'underflow_edge': required - 1,
                  'too_tall': 1025, 'height_max': 2047}.get(reason, required)
        gas = {'output_unfunded': 2, 'input_unfunded': 5}.get(reason, 10000)
        hot = gas | (height << 32)
        inputs = dict(run=run, frame=frame, code=9, clock=5, pc=1,
                      hot=hot, code_size=1, source_opcode=opcode)
        visits = []
        sends = [[2, opcode, run, 5, frame, 9, 1, hot, 1]]
        receives = [[16, run, frame, 6, 2, 0, 0, 0, 0]]
        if reason.startswith(('underflow', 'too_tall', 'height_max')):
            name = PREFIX + '_source_fault'
        else:
            input_fails = reason.startswith('input')
            name = PREFIX + ('_input_memory_fault' if input_fails else '_output_memory_fault')
            output_offset = [MAX] * 4 if reason == 'input_geometry' else [0] * 4
            output_length = [0 if reason == 'input_geometry' else 32, 0, 0, 0]
            if reason == 'output_geometry':
                output_offset = [1 << 26, 0, 0, 0]
                output_length = [1, 0, 0, 0]
            limbs(inputs, 'output_offset', output_offset)
            limbs(inputs, 'output_length', output_length)
            inputs.update(output_offset_time=0, output_length_time=0, quoted_extent=1)
            for index, value in [(1, output_offset), (0, output_length)]:
                sends.append(memory(frame, index, 0, value))
                receives.append(memory(frame, index, 5, value))
            if input_fails:
                input_offset = [1 << 26, 0, 0, 0] if reason == 'input_geometry' else [0] * 4
                input_length = [1 if reason == 'input_geometry' else 64, 0, 0, 0]
                output_gas = 10000 if reason == 'input_geometry' else 2
                output_extent = 0 if reason == 'input_geometry' else 1
                inputs.update(input_offset_time=0, input_length_time=0,
                              output_gas=output_gas, output_extent=output_extent,
                              quoted_extent=1 if reason == 'input_geometry' else 2)
                limbs(inputs, 'input_offset', input_offset)
                limbs(inputs, 'input_length', input_length)
                for index, value in [(3, input_offset), (2, input_length)]:
                    sends.append(memory(frame, index, 0, value))
                    receives.append(memory(frame, index, 5, value))
                visits.append(quote('empty' if reason == 'input_geometry' else 'grow',
                                    gas, 0, output_offset, output_length))
                visits.append(quote('geometry' if reason == 'input_geometry' else 'unfunded',
                                    output_gas, output_extent, input_offset, input_length))
            else:
                visits.append(quote('geometry' if reason == 'output_geometry' else 'unfunded',
                                    gas, 0, output_offset, output_length))
        visits.insert(0, dict(name=name, inputs=inputs))
        visits.append(dict(name='shared_fault', inputs=dict(run=run, frame=frame, code=9,
                      clock=6, pc=1, hot=height << 32, code_size=1)))
        cases.append(dict(opcode=opcode, reason=reason, visits=visits,
                          boundary=dict(resources=dict(sends=sends, receives=receives), calls=[])))
Path('.local/call-fault-fixtures.json').write_text(json.dumps(cases))
