import copy
import json
from pathlib import Path

MAX = (1 << 64) - 1
PARENT_OWNER = [11, 12, 13]
PARENT_CALLER = [41, 42, 43, 0]
PARENT_VALUE = [7, 8, 9, 10]
base = json.loads(Path('.local/call-delegate-fixtures.json').read_text())
cases = []

def limbs(inputs, prefix, values):
    inputs.update({f'{prefix}_{index}': value for index, value in enumerate(values)})

for address, opcode in [(0, 0xF1), (18, 0xF2), (255, 0xFA), (257, 0xF4), (MAX, 0xF1)]:
    for cold in [False, True]:
        source_index = ({0xF1: 0, 0xF2: 0, 0xFA: 3, 0xF4: 5} if not cold else
                        {0xF1: 1, 0xF2: 1, 0xFA: 4, 0xF4: 6})[opcode]
        case = copy.deepcopy(base[source_index])
        case.update(opcode=opcode, target_address=address, cold=cold, delegate=(opcode == 0xF4))
        parent_static = case['parent_static']
        owner = PARENT_OWNER if opcode in [0xF2, 0xF4] else [address, 0, 0]
        epoch = MAX - 1 if opcode in [0xF2, 0xF4] else MAX
        child_static = parent_static | int(opcode == 0xFA)
        case['child_epoch'] = epoch
        target_word = [address, 0, 0xFEED << 32, MAX]
        for visit in case['visits']:
            name, inputs = visit['name'], visit['inputs']
            if 'source_opcode' in inputs and not name.startswith('opcode_family_ADDRESS_'):
                inputs['source_opcode'] = opcode
            if 'target_low' in inputs:
                inputs.update(target_low=address, target_middle=0, target_high=0)
            if 'prepare_' in name:
                inputs['code_word_3'] = opcode << 56
                limbs(inputs, 'target_word', target_word)
            if name.startswith('call_resolve_zero_value_'):
                visit['name'] = name.replace('_code_high_address', '_code_low_address')
                inputs.pop('target_middle', None)
                inputs.pop('target_high', None)
            if name == 'declare_cold_frame_profile':
                limbs(inputs, 'address_final_value', [*owner, 0])
                limbs(inputs, 'caller_final_value', PARENT_CALLER if opcode == 0xF4 else [*PARENT_OWNER, 0])
                limbs(inputs, 'call_value_final_value', PARENT_VALUE if opcode == 0xF4 else [0] * 4)
                limbs(inputs, 'storage_context_final_value',
                      [owner[0], owner[1], owner[2] | (child_static << 32) | (9 << 33), epoch])
            if name in ['declare_account_fields_1', 'declare_account_warmth_1']:
                inputs.update(owner_low_0=address, owner_middle_0=0, owner_high_0=0)
            if name == 'declare_journal_1':
                limbs(inputs, 'final_header_0', [address, 0, 14 << 32, 9])
        target_index = 5 if opcode in [0xF1, 0xF2] else 4
        for side in ['sends', 'receives']:
            for message in case['boundary']['resources'][side]:
                if message[0] == 2:
                    message[1] = opcode
                if message[:3] == [1, 5, 9]:
                    message[8] = opcode << 56
                if message[:4] == [1, 3, 5, target_index]:
                    message[5:] = target_word
                if message[:4] in [[101, 4, 16, 3], [101, 4, 14, 3]]:
                    message[4:7] = [address, 0, 0]
        cases.append(case)

# Fixture inputs follow the published named source ABI exactly; discarded
# full-operand bits remain independently present in the actual stack ports.
all_sources = json.loads(Path('.local/word-dsl-v2-call-low-address.json').read_text())
engine_sources = json.loads(Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json').read_text())
all_sources += [source for source in engine_sources if source['name'] in ['copy_resource_slice_done', 'copy_resource_resume']]
declared = {source['name']: {word['name'] for word in source['inputs']} for source in all_sources}
for case in cases:
    for visit in case['visits']:
        visit['inputs'] = {name: value for name, value in visit['inputs'].items()
                           if name in declared[visit['name']]}
Path('.local/call-low-address-fixtures.json').write_text(json.dumps(cases))
