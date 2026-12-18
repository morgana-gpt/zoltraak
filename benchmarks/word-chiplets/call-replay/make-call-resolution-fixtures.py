import copy,json
from pathlib import Path
MAX=(1<<64)-1
ENTRY='opcode_family_CALL_0xF1__CALLCODE_0xF2__STATICCALL_0xFA_entry_zero_value'
def limbs(d,p,v):d.update({f'{p}_{i}':x for i,x in enumerate(v)})
def mem(ns,owner,key,t,v):return [1,ns,owner,key,t,*v]
def state_inputs(d,p):
 limbs(d,f'{p}_balance_0',[0]*4);limbs(d,f'{p}_code_hash_0',[11,12,13,14])
 d.update({f'{p}_nonce_0':1,f'{p}_code_owner_0':7,f'{p}_full_code_size_0':1,f'{p}_exists_0':1,f'{p}_persistent_epoch_0':MAX})
base=json.loads(Path('.local/call-entry-fixtures.json').read_text());cases=[]
for op,fault,cold in [(0xf1,False,False),(0xf2,False,True),(0xf1,True,True)]:
 case=copy.deepcopy(next(c for c in base if c['opcode']==op and c['fault']==fault and c['parent_static']==0))
 vs=case['visits'];ed=vs[0]['inputs'];ed['call_ticket']=8
 ed['journal_frontier']=10 if cold else 0;ed['trail_top']=int(cold)
 # Real preparation reserved the result cell at the original CALL timestamp.
 for v in vs:
  d=v['inputs'];n=v['name']
  if n=='declare_cold_frame_profile':d['parent_copy_final_value_2']=int(cold)
  if n.startswith('frame_call_return_'):
   d['rollback_mark']=int(cold)
   if 'trail_top' in d:d['trail_top']=int(cold)
   if 'descriptor_time' in d:d['descriptor_time']=9;d['size_time']=9;d['result_time']=8
  if n=='revert_done':d['trail_top']=int(cold);d['mark']=int(cold)
 # The resolver consumes precisely the common named packet input fields.
 common=['run','call_ticket','clock','source_opcode','parent_frame','parent_code','parent_pc','parent_hot','parent_code_size','parent_dispatch','storage_owner_low','storage_owner_middle','storage_owner_scope_flags','storage_persistent_epoch','target_low','target_middle','target_high','requested_gas','input_offset','input_length','output_offset','output_length']
 rd={n:ed[n] for n in common};rd.update(clock=9,parent_hot=(10000+(2600 if cold else 100))|(1<<32),account_nonce=1,account_code_owner=7,account_code_size_exists=1|(1<<32),account_persistent_epoch=MAX,metadata_time=0,warm_time=0,property_time=0,old_return_owner=0,old_return_offset=0,old_return_length=0,old_return_size=0,return_descriptor_time=0,return_size_time=0)
 if cold:rd.update(journal_frontier=0,trail_top=0,journal_time=0)
 vs.insert(0,dict(name=f'call_resolve_zero_value_{"cold" if cold else "warm"}_code_high_address',inputs=rd))
 ad=dict(run=3,initial_clock=0,final_clock=100,owner_low_0=21,owner_middle_0=22,owner_high_0=23,balance_final_time_0=0,hash_final_time_0=0,metadata_final_time_0=9)
 state_inputs(ad,'initial');state_inputs(ad,'final');vs.append(dict(name='declare_account_fields_1',inputs=ad))
 wd=dict(run=3,initial_clock=0,final_clock=100,transaction_scope=9,owner_low_0=21,owner_middle_0=22,owner_high_0=23,initial_warm_0=int(not cold),final_warm_0=1,warm_final_time_0=9)
 vs.append(dict(name='declare_account_warmth_1',inputs=wd))
 final_frontier=12 if fault else 11
 vs.append(dict(name='declare_journal_head_anchor',inputs=dict(run=3,initial_frontier=0,final_frontier=final_frontier,final_top=int(cold),capacity=int(cold),final_clock=100)))
 vs.append(dict(name='declare_journal_anchor',inputs=dict(run=3,final_cursor=int(cold),capacity=int(cold),final_clock=100)))
 if cold:
  jd=dict(run=3,cursor=0,capacity=1,final_clock=100,key_0=0,final_time_0=9)
  limbs(jd,'final_header_0',[21,22,23|(14<<32),9]);limbs(jd,'final_key_0',[0]*4);limbs(jd,'final_previous_0',[0]*4)
  vs.append(dict(name='declare_journal_1',inputs=jd))
 resources=case['boundary']['resources'];sends=resources['sends'];receives=resources['receives']
 # Replace the resolved boundary packet with the prepared packet consumed by lookup.
 packet=sends[0][:28];packet[0]=28;packet[2]=8;packet[3]=9;packet[8]=rd['parent_hot'];assert len(packet)==28
 sends[0]=packet
 sends[:]=[t for t in sends if t[0]!=21];receives[:]=[t for t in receives if t[0]!=21]
 sends.append([108,3,0,final_frontier,int(cold),int(cold),100])
 raw=[0]*4+[11,12,13,14]+[1,7,1,1,MAX]
 sends.append([101,4,16,3,21,22,23,0,100,*raw,*raw]);sends.append([101,4,14,3,21,22,23,9,0,100,int(not cold)])
 sends.append(mem(7,7,0,0,[0]*4));receives.append(mem(7,7,0,9,[0]*4))
 for t in sends:
  if t[:4]==[1,3,5,0]:t[4]=8
 case['cold']=cold;cases.append(case)
Path('.local/call-resolution-fixtures.json').write_text(json.dumps(cases))
