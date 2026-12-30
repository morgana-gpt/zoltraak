import json
from pathlib import Path
MAX=(1<<64)-1
ENTRY='opcode_family_CALL_0xF1__CALLCODE_0xF2__STATICCALL_0xFA_entry_zero_value'
PROFILE=[(0x30,'address'),(0x33,'caller'),(0x34,'call_value'),(0x36,'calldata_size'),(0x3d,'returndata_size'),(0x100,'calldata_descriptor'),(0x101,'returndata_descriptor'),(0x102,'storage_context'),(0x103,'refund'),(0x104,'depth'),(0x110,'parent_identity'),(0x111,'parent_hot'),(0x112,'parent_copy')]
def limbs(d,p,v):d.update({f'{p}_{i}':x for i,x in enumerate(v)})
def mem(ns,owner,key,t,v):return [1,ns,owner,key,t,*v]
cases=[]
for op,stat,fault in [(0xf1,0,False),(0xf1,1,False),(0xf2,0,False),(0xfa,0,False),(0xf1,0,True)]:
 visits=[]
 def visit(name,d):visits.append({'name':name,'inputs':d.copy()})
 code=[0,0,0,(0x0c<<56) if fault else 0]
 ed=dict(run=3,call_ticket=1,clock=10,source_opcode=op,parent_frame=5,parent_code=9,parent_pc=1,parent_hot=10000|(1<<32),parent_code_size=1,parent_dispatch=0,storage_owner_low=11,storage_owner_middle=12,storage_owner_scope_flags=13|(stat<<32)|(9<<33),storage_persistent_epoch=MAX-1,target_low=21,target_middle=22,target_high=23,requested_gas=3000,input_offset=0,input_length=0,output_offset=0,output_length=0,executed_code_owner=7,executed_code_size=1,recipient_nonce=1,recipient_code_owner=7,recipient_code_size_exists=1|(1<<32),recipient_persistent_epoch=MAX,child_frame=100,ram_limit=0,stack_limit=0,final_clock=100,parent_depth=0,depth_time=0,journal_frontier=0,trail_top=0,code_time=0)
 limbs(ed,'first_code',code);visit(ENTRY,ed)
 owner=[11,12,13] if op==0xf2 else [21,22,23]
 epoch=MAX-1 if op==0xf2 else MAX
 child_static=stat|int(op==0xfa)
 cold=[[*owner,0],[11,12,13,0],[0]*4,[0]*4,[0]*4,[5,0,0,0],[0]*4,[owner[0],owner[1],owner[2]|(child_static<<32)|(9<<33),epoch],[0]*4,[1,0,0,0],[5,9,1,1],[7000|(1<<32),0,0,0],[0]*4]
 decl=dict(run=3,owner=100,final_clock=100)
 for i,(_,name) in enumerate(PROFILE):
  decl[f'{name}_final_time']=11 if i>=10 or (not fault and i==8) else 10
  limbs(decl,f'{name}_final_value',cold[i])
 visit('declare_cold_frame_profile',decl)
 for ns in [0,3]:visit('declare_scratch_anchor',dict(run=3,owner=100,final_cursor=0,word_limit=0,final_clock=100,namespace=ns))
 child_gas=0 if fault else 3000
 visit('shared_fault' if fault else 'opcode_STOP_0x00_variant_1',dict(run=3,frame=100,code=7,clock=11,pc=1,hot=child_gas,code_size=1))
 ret=dict(run=3,child_frame=100,clock=11,child_gas=child_gas,return_owner=0,return_offset=0,return_length=0,status=2,parent_frame=5,parent_code=9,parent_code_size=1,parent_pc=1,parent_hot=7000|(1<<32),parent_dispatch=0,output_offset=0,output_capacity=0,rollback_mark=0,result_time=0,descriptor_time=0,size_time=0,saved_time=10,child_refund=0,parent_refund=0,child_refund_time=10,parent_refund_time=0,trail_top=0,previous_frontier=11)
 for p in ['old_result','old_descriptor','old_size']:limbs(ret,p,[0]*4)
 visit('frame_call_return_failure' if fault else 'frame_call_return_success',ret)
 resumed_gas=7000 if fault else 10000
 hot=resumed_gas|(1<<32)
 if fault:
  visit('revert_done',dict(run=3,clock=12,trail_top=0,mark=0,rollback_frame=100))
  visit('frame_call_return_after_rollback',dict(run=3,child_frame=100,ticket=11,parent_dispatch=0,parent_frame=5,parent_code=9,parent_pc=1,resumed_hot=hot,parent_code_size=1,return_owner=0,return_offset=0,copy_size=0,output_offset=0,rollback_mark=0,rollback_clock=12))
 visit('copy_resource_slice_done',dict(run=3,whole_ticket=11,clock=12,space=0,source_owner=0,source_address=0,target_owner=5,target_address=0,remaining=0,valid=0,backward=0))
 visit('copy_resource_resume',dict(run=3,whole_ticket=11,dispatch=0,frame=5,code=9,pc=1,hot=hot,code_size=1,completed_clock=12))
 visit('opcode_STOP_0x00_variant_1',dict(run=3,frame=5,code=9,clock=12,pc=1,hot=hot,code_size=1))
 packet=[29,3,1,10,op,5,9,1,10000|(1<<32),1,0,11,12,13|(stat<<32)|(9<<33),MAX-1,21,22,23,3000,*([0]*4),0,0,0,0,0,7,1,0,0,1,7,1|(1<<32),MAX]
 assert len(packet)==36
 sends=[packet,[27,100],mem(4,5,0x104,0,[0]*4),[21,3,0,0],mem(5,7,0,0,code),mem(3,5,0,0,[0]*4),mem(4,5,0x101,0,[0]*4),mem(4,5,0x3d,0,[0]*4)]
 receives=[[27,101],mem(4,5,0x104,10,[0]*4),[21,3,12 if fault else 11,0],mem(5,7,0,10,code),mem(3,5,0,11,[int(not fault),0,0,0]),mem(4,5,0x101,11,[0]*4),mem(4,5,0x3d,11,[0]*4),[16,3,5,12,0,resumed_gas,0,0,0]]
 if not fault:
  sends.append(mem(4,5,0x103,0,[0]*4));receives.append(mem(4,5,0x103,11,[0]*4))
 cases.append(dict(opcode=op,parent_static=stat,fault=fault,child_epoch=epoch,visits=visits,boundary=dict(resources=dict(sends=sends,receives=receives),calls=[])))
Path('.local/call-entry-fixtures.json').write_text(json.dumps(cases))
