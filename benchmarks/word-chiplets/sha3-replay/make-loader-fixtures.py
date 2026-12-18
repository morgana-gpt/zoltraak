#!/usr/bin/env python3
"""Replace the reviewed one-hop fixture's external hash pair with actual BE visits."""
import argparse
import copy
import importlib.util
import json
from pathlib import Path

HERE=Path(__file__).resolve().parent
reference_spec=importlib.util.spec_from_file_location('byte_reference',HERE/'make-fixtures.py')
reference=importlib.util.module_from_spec(reference_spec)
reference_spec.loader.exec_module(reference)
MAX=(1<<64)-1

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('one_hop_fixtures',type=Path)
    parser.add_argument('output',type=Path)
    args=parser.parse_args()
    original=json.loads(args.one_hop_fixtures.read_text())
    result=[]
    for selected in [0,5,6]:
        case=copy.deepcopy(original[selected])
        scanner=next(v for v in case['visits'] if v['name']=='code_scan_direct_partial')
        values=scanner['inputs']
        owner=values['handle']
        assert values['code_size']==23 and values['index']==0
        code=b''.join(values[f'code_word_{i}'].to_bytes(8,'big') for i in [3,2,1,0])
        digest=reference.keccak(code[:23])
        expected=[int.from_bytes(digest[24-8*i:32-8*i],'big') for i in range(4)]
        old_complete=next(v for v in case['visits'] if v['name']=='code_load_hash_complete')
        assert expected==[old_complete['inputs'][f'digest_{i}'] for i in range(4)]
        assert old_complete['inputs']['hash_ticket']==6 and old_complete['inputs']['clock']==7
        values['rom_final_time']=max(values['rom_final_time'],6)
        for visit in case['visits']:
            v=visit['inputs']
            if v.get('executed_code_owner')==owner and v.get('code_time')==5:
                v['code_time']=6
        header=dict(run=3,hash_ticket=6,clock=6,source_space=5,source_owner=owner,source_address=0,remaining=23)
        tail=header.copy()
        tail.update({f'sponge_lane_{i}':0 for i in range(25)})
        tail.update({f'source_cell_0_{i}':values[f'code_word_{i}'] for i in range(4)})
        tail['source_cell_0_time']=5
        tail.update({f'source_cell_1_{i}':MAX for i in range(4)})
        tail['source_cell_1_time']=MAX
        inserted=[dict(name='keccak_be_begin_nonempty',inputs=header),
            dict(name='keccak_be_tail_one_to_32_word_alignment_0',inputs=tail)]
        index=case['visits'].index(old_complete)
        case['visits'][index:index]=inserted
        for side in ['sends','receives']:
            case['boundary']['resources'][side]=[
                m for m in case['boundary']['resources'][side]
                if not (m[0]==32 and m[1:6]==[3,6,6,5,owner])
                and not (m[0]==34 and m[1:4]==[3,6,7] and m[-2:]==[5,owner])]
        assert not any(m[0] in [32,34,118] for side in case['boundary']['resources'].values() for m in side)
        case['loader_hash_digest']=expected
        case['loader_hash_bytes']=list(code[:23])
        case['original_case']=selected
        result.append(case)
    args.output.write_text(json.dumps(result,separators=(',',':'))+'\n')

if __name__=='__main__':main()
