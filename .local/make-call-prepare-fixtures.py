import copy,json
from pathlib import Path
MAX=(1<<64)-1
base=json.loads(Path('.local/call-resolution-fixtures.json').read_text())
def limbs(d,p,v):d.update({f'{p}_{i}':x for i,x in enumerate(v)})
def mem(ns,owner,key,t,v):return [1,ns,owner,key,t,*v]
cases=[]
for op,fault,cold,grow in [(0xf1,False,False,False),(0xf2,False,True,True),(0xf1,True,True,False),(0xfa,False,False,False),(0xfa,False,True,True)]:
 origin=next(c for c in base if c['opcode']==(0xf1 if op==0xfa and not cold else 0xf2 if op==0xfa else op) and c['fault']==fault and c['cold']==cold)
 case=copy.deepcopy(origin);case['opcode']=op;case['grow']=grow;vs=case['visits'];extent=int(grow);packed_extent=extent<<43;price=2600 if cold else 100
 for v in vs:
  d=v['inputs'];n=v['name']
  if 'source_opcode'in d:d['source_opcode']=op
  if 'parent_pc'in d:d['parent_pc']=2
  if 'parent_code_size'in d:d['parent_code_size']=2
  if 'parent_hot'in d:d['parent_hot']+=packed_extent
  if 'resumed_hot'in d:d['resumed_hot']+=packed_extent
  if 'input_length'in d:d['input_length']=32 if grow else 0
  if n=='declare_cold_frame_profile':
   d['parent_identity_final_value_2']=2;d['parent_identity_final_value_3']=2;d['parent_hot_final_value_0']+=packed_extent
   if op==0xfa:d['storage_context_final_value_2']|=1<<32
   if grow:d['calldata_size_final_value_0']=32;d['calldata_descriptor_final_value_2']=32
  if n=='copy_resource_resume' or(n=='opcode_STOP_0x00_variant_1'and d['frame']==5):d['pc']=2;d['code_size']=2;d['hot']+=packed_extent
 # The target account is the storage owner for STATICCALL, unlike the CALLCODE template.
 if op==0xfa:
  case['child_epoch']=MAX
  for v in vs:
   if v['name']=='declare_cold_frame_profile':
    d=v['inputs'];limbs(d,'address_final_value',[21,22,23,0]);limbs(d,'storage_context_final_value',[21,22,23|(1<<32)|(9<<33),MAX])
 count=6 if op==0xfa else 7;prep_gas=10000+price+(3 if grow else 0);hot=prep_gas|(count<<32)
 pd=dict(run=3,frame=5,code=9,clock=8,pc=1,hot=hot,code_size=2,source_opcode=op,input_length=32 if grow else 0,output_length=0,storage_owner_low=11,storage_owner_middle=12,storage_owner_scope_flags=13|(9<<33),storage_persistent_epoch=MAX-1,storage_context_time=0,code_time=0)
 gas=[3000,0,0,0];target=[21,22,23|(0xfeed<<32),MAX];input_offset=[0]*4 if grow else [MAX]*4;output_offset=[MAX]*4;code=[0,0,0,op<<56]
 for prefix,value in [('requested_gas',gas),('target_word',target),('input_offset',input_offset),('output_offset',output_offset),('code_word',code)]:limbs(pd,prefix,value)
 for i in range(count):pd[f'argument_time_{i}']=0
 if grow:pd['memory_gas']=10000+price
 family='opcode_STATICCALL_0xFA_prepare_' if op==0xfa else 'opcode_family_CALL_0xF1__CALLCODE_0xF2_prepare_zero_value_'
 vs.insert(0,dict(name=family+('grow'if grow else'within'),inputs=pd))
 if grow:
  md=dict(gas=prep_gas,old_extent=0);limbs(md,'offset',[0]*4);limbs(md,'count',[32,0,0,0]);vs.append(dict(name='memory_grow',inputs=md))
 r=case['boundary']['resources'];r['sends']=[t for t in r['sends']if t[0]!=28 and t[:4]!=[1,3,5,0]]
 r['sends'].append([2,op,3,8,5,9,1,hot,2]);context=[11,12,13|(9<<33),MAX-1]
 r['sends'].extend([mem(4,5,0x102,0,context),mem(5,9,0,0,code)]);r['receives'].extend([mem(4,5,0x102,8,context),mem(5,9,0,8,code)])
 args=[gas,target]+([[0]*4]if count==7 else[])+[input_offset,[32 if grow else 0,0,0,0],output_offset,[0]*4]
 assert len(args)==count
 for i,a in enumerate(args):
  index=count-1-i;r['sends'].append(mem(3,5,index,0,a))
  if index!=0:r['receives'].append(mem(3,5,index,8,a))
 cases.append(case)
Path('.local/call-prepare-fixtures.json').write_text(json.dumps(cases))
