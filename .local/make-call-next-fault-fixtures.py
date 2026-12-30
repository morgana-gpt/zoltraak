import copy,json
from pathlib import Path
MAX32=(1<<32)-1
base=json.loads(Path('.local/call-prepare-fixtures.json').read_text());cases=[]
for original in base:
 case=copy.deepcopy(original);vs=case['visits'];case['memory_conformation']='grow'if case['grow']else'empty'
 for v in vs:
  n=v['name'];d=v['inputs']
  if'prepare_'in n:
   v['name']=n.rsplit('_',1)[0]+'_completed_next_fault';d['memory_gas']=10000+(2600 if case['cold']else 100);d['code_word_3']|=0x0c<<48
  if'parent_dispatch'in d:d['parent_dispatch']=65536
  if n=='declare_cold_frame_profile':d['parent_hot_final_value_1']=65536
  if n=='frame_call_return_after_rollback':d['resumed_hot']&=~MAX32
  if n=='copy_resource_resume':d['dispatch']=65536;d['hot']&=~MAX32
  if n=='opcode_STOP_0x00_variant_1'and d['frame']==5:v['name']='shared_fault';d['hot']&=~MAX32
 if not case['grow']:
  md=dict(gas=10000+(2600 if case['cold']else 100),old_extent=0)
  for p in['offset','count']:
   for i in range(4):md[f'{p}_{i}']=0
  vs.append(dict(name='memory_empty',inputs=md))
 for side in['sends','receives']:
  for t in case['boundary']['resources'][side]:
   if t[:3]==[1,5,9]:t[8]|=0x0c<<48
   if t[:3]==[16,3,5]:t[4]=2;t[5]=0
 cases.append(case)
# The same rare body also handles an actual already-paid nonempty range.
c=copy.deepcopy(cases[0]);c['memory_conformation']='within';packed_extent=1<<43
for v in c['visits']:
 d=v['inputs'];n=v['name']
 if'prepare_'in n:d['hot']+=packed_extent;d['input_length']=32;d.update({f'input_offset_{i}':0 for i in range(4)})
 if'parent_hot'in d:d['parent_hot']+=packed_extent
 if'input_length'in d:d['input_length']=32
 if n=='declare_cold_frame_profile':d['calldata_size_final_value_0']=32;d['calldata_descriptor_final_value_2']=32;d['parent_hot_final_value_0']+=packed_extent
 if n=='copy_resource_resume' or(n=='shared_fault'and d['frame']==5):d['hot']+=packed_extent
 if n=='memory_empty':v['name']='memory_within';d['old_extent']=1;d['count_0']=32
for side in['sends','receives']:
 for t in c['boundary']['resources'][side]:
  if t[0]==2:t[7]+=packed_extent
  if t[:4]==[1,3,5,3]:t[5:]=[0]*4
  if t[:4]==[1,3,5,2]:t[5:]=[32,0,0,0]
cases.append(c)
Path('.local/call-next-fault-fixtures.json').write_text(json.dumps(cases))
