import json,subprocess,random,shutil
from pathlib import Path
U=(1<<64)-1;M=(1<<256)-1
p=subprocess.Popen(['.local/bitz/arithmetic/server','.local/bitz/arithmetic/source.json'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
accepted=[];rejected=[];serial=0

def words(n):return[((n&M)>>(64*i))&U for i in range(4)]
def ask(command):
 p.stdin.write(json.dumps(command)+'\n');p.stdin.flush();line=p.stdout.readline();assert line,p.poll();return json.loads(line)
def run(name,args,tag,valid=True):
 r=ask(dict(op='run',name=name,args=args,tag=tag));assert('error'not in r)==valid,(name,args,r);return r

def window(n,d,label,valid=True,local=True,**settings):
 global serial
 serial+=1;tag='window'+str(serial);runid=7000+serial;frame=8000+serial;code=9000+serial
 C=10;pc=settings.get('pc',1);size=settings.get('size',2);gas=settings.get('gas',100);h=settings.get('height',2);paid=777
 old=[settings.get('top_ts',1),settings.get('lower_ts',1),settings.get('code_ts',1)]
 raw=words(int.from_bytes(bytes([2,settings.get('next_byte',0)])+bytes(30),'big'))
 args=[runid,frame,code,C,pc,gas,h,size]+raw+words(n)+words(d)+old+[U,paid]+words(n*d)
 if'mutate'in settings:settings['mutate'](args)
 r=run('opcode_2_variant_2',args,tag+':op',local)
 if not local:rejected.append(dict(label=label,kind='matrix',error=r['error']));print('reject-local',label,flush=True);return
 control=next(x for x in r['sends']if x[0]==2)
 fault=settings.get('next_byte',0)==0x0c
 halt=run('shared_fault'if fault else'opcode_0_variant_1',[control[2],control[4],control[5],control[3],control[6],control[7],control[8],control[9],control[10]],tag+':halt')
 halt=next(x for x in halt['sends']if x[0]==16)
 actual_n=settings.get('actual_n',n);actual_d=settings.get('actual_d',d)
 initial=[[2,settings.get('actual_opcode',2),runid,C,frame,code,pc,gas,h,size,paid],
  [1,3,frame,h-1,old[0],*words(actual_n)],[1,3,frame,h-2,old[1],*words(actual_d)]]
 final=[halt,[1,3,frame,h-1,C,*words(actual_n)],
  [1,3,frame,h-2,C,*words(settings.get('final_result',n*d))]]
 if pc<size:initial.append([1,5,code,pc//32,old[2],*raw]);final.append([1,5,code,pc//32,C,*raw])
 result=ask(dict(op='finish',prefix=tag+':',initial=initial,final=final));assert result.get('balanced')==valid,(label,result)
 if valid:
  assert result['visits']['integer_mul64_wide']==1 and result['visits']['integer_mul256_wide']==1 and result['total_visits']==4,result
  accepted.append(dict(label=label,n=str(n),d=str(d),args=args,initial=initial,final=final,result=result))
  if label=='maximal-product':pass # shutil.copyfile('.local/bitz/arithmetic/evm-mul-narrow-current-frames.json','.local/bitz/arithmetic/evm-mul-narrow-maximal-window-frames.json')
  print('pass',label,flush=True)
 else:
  if settings.get('only_receipt'):assert all(k[0]==0 for k,v in result['residual']),result
  rejected.append(dict(label=label,kind='boundary',result=result));print('reject-boundary',label,flush=True)

def pipeline(n,d,label):
 global serial
 serial+=1;tag='program'+str(serial);runid=7000+serial;frame=8000+serial;code=9000+serial
 raw_bytes=b'\x7f'+d.to_bytes(32,'big')+b'\x7f'+n.to_bytes(32,'big')+b'\x02\x00'
 raw=[words(int.from_bytes(raw_bytes[i:i+32].ljust(32,b'\0'),'big'))for i in range(0,len(raw_bytes),32)]
 stamp=[0]*len(raw);stack={};control=[2,0x7f,runid,8,frame,code,1,106,0,len(raw_bytes),0]
 initial=[control.copy(),[5,3,runid,frame,2,1000]]+[[1,5,code,i,0,*w]for i,w in enumerate(raw)]
 def apply(r):
  for x in r['sends']:
   if x[:2]==[1,3]:stack[x[3]]=x
   if x[:2]==[1,5]:stamp[x[3]]=x[4]
  return next((x for x in r['sends']if x[0]in[2,16]),None)
 for i in range(2):
  index=control[6]//32
  args=[runid,frame,code,control[3],control[6],control[7],control[8],len(raw_bytes)]+raw[index]+raw[index+1]+[0]*4+[stamp[index],stamp[index+1],0,U,0,0x7f]
  control=apply(run('opcode_family_push_variant_2',args,tag+':push'+str(i)))
 assert control==[2,2,runid,10,frame,code,67,100,2,68,0],control
 args=[runid,frame,code,10,67,100,2,68]+raw[2]+words(n)+words(d)+[stack[1][4],stack[0][4],stamp[2],U,0]+words(n*d)
 control=apply(run('opcode_2_variant_2',args,tag+':mul'))
 assert stack[0][5:]==words(n*d) and stack[1][5:]==words(n)
 halt=apply(run('opcode_0_variant_1',[runid,frame,code,control[3],control[6],control[7],control[8],68,0],tag+':stop'))
 assert halt==[16,runid,frame,11,0,95,0,0,0],halt
 run('declare_scratch_3_2',[runid,frame,0,2,1000]+[x for i in[0,1]for x in[i,stack[i][4],*stack[i][5:]]],tag+':declare')
 run('declare_anchor_3',[runid,frame,2,2,1000],tag+':anchor')
 final=[halt]+[[1,5,code,i,ts,*w]for i,(ts,w)in enumerate(zip(stamp,raw))]
 result=ask(dict(op='finish',prefix=tag+':',initial=initial,final=final));assert result['balanced'] and result['total_visits']==8,result
 pass # shutil.copyfile('.local/bitz/arithmetic/evm-mul-narrow-current-frames.json','/tmp/evm-mul-narrow-'+label+'-frames.json')
 accepted.append(dict(label=label,n=str(n),d=str(d),initial=initial,final=final,result=result));print('PROGRAM',label,flush=True)
try:
 pairs=[(0,0),(0,U),(U,0),(1,U),(U,1),(U,U),(1<<63,1<<63),(U,2),(17,5),(0xffffffff,0xffffffff),((1<<32)+1,(1<<32)-1)]
 rng=random.Random(1227);pairs +=[(rng.getrandbits(64),rng.getrandbits(64))for _ in range(16)]
 for i,(n,d)in enumerate(pairs):window(n,d,'maximal-product'if(n,d)==(U,U)else'mul-'+str(i))
 window(U,U,'EOF-exact-cancelling-code',size=1,code_ts=U)
 window(U,U,'exact-gas-height1024',gas=5,height=1024)
 for slot in[13,14,15,17,18,19,27,28]:window(U,U,'pruned-private-'+str(slot),mutate=lambda a,slot=slot:a.__setitem__(slot,U))
 window(U,U,'all-pruned-private-hints',mutate=lambda a:[a.__setitem__(i,U)for i in[13,14,15,17,18,19,27,28]])
 for limb in[1,2,3]:
  window(17,5,'public-top-upper-'+str(limb),valid=False,actual_n=17+(1<<(64*limb)))
  window(17,5,'public-lower-upper-'+str(limb),valid=False,actual_d=5+(1<<(64*limb)))
 for limb in[2,3]:window(17,5,'public-result-upper-'+str(limb),valid=False,final_result=85+(1<<(64*limb)))
 for limb in[0,1]:
  delta=1<<(64*limb)
  window(17,5,'wrong-helper-result-'+str(limb),valid=False,final_result=85+delta,only_receipt=True,mutate=lambda a,limb=limb:a.__setitem__(25+limb,a[25+limb]+1))
 for label,settings in [('gas',dict(gas=4)),('underflow',dict(height=1)),('height',dict(height=1025)),('top-ts',dict(top_ts=10)),('lower-ts',dict(lower_ts=10)),('code-ts',dict(code_ts=10))]:window(17,5,'bad-'+label,valid=False,local=False,**settings)
 for label,index,value in [('clock0',3,0),('clock-wrap',3,U),('PC-wrap',4,U),('gas-carrier',5,(1<<32)+100),('height-carrier',6,(1<<11)+2)]:window(17,5,'bad-'+label,valid=False,local=False,mutate=lambda a,index=index,value=value:a.__setitem__(index,value))
 window(17,5,'wrong-source-byte',valid=False,actual_opcode=3)
 window(17,5,'undefined-successor-needs-pessimistic',valid=False,next_byte=0x0c)
 for i,(n,d)in enumerate([(0,U),(1,U),(U,U),(1<<63,U)]):pipeline(n,d,'push32-'+str(i))
 Path('.local/bitz/arithmetic/evm-mul-narrow-report.json').write_text(json.dumps(dict(accepted=accepted,rejected=rejected),indent=2))
 print('SUMMARY',len(accepted),'accepted',len(rejected),'rejected',sum(x['result']['total_visits']for x in accepted),'visits',flush=True)
finally:p.stdin.close();p.wait()
