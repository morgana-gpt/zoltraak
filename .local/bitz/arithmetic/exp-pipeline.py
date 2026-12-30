import json,subprocess,collections,random
from pathlib import Path
MASK=(1<<64)-1;MOD=1<<256;MAX=MOD-1
L=lambda x,n=4:[(x>>(64*i))&MASK for i in range(n)]
I=lambda a:sum(x<<(64*i)for i,x in enumerate(a))
W=lambda b:L(int.from_bytes(b.ljust(32,b'\0'),'big'))
def mem(ns,o,k,t,v):return[1,ns,o,k,t,*L(v)]
def rank(t):
 r=I(t[5:9]);return(4*r+4 if t[4]==0 else 8*r+3)if t[0]==103 else(8*r+7 if t[4]==0 else 8*r+2)if t[0]==105 else 0
with subprocess.Popen(['.local/bitz/arithmetic/server','.local/bitz/arithmetic/source.json'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)as p:
 ready=json.loads(p.stdout.readline());assert ready['ready'];print('READY',ready['components'],flush=True);good=[];bad=[];all_i=[];all_f=[]
 def rpc(**c):
  p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();q=p.stdout.readline();assert q,p.poll();return json.loads(q)
 def invoke(tag,n,a,valid=True):
  r=rpc(op='run',name=n,args=a,tag=tag);assert('error'not in r)==valid,(tag,n,r);return r
 def finish(tag,i,f,valid=True,**extra):
  r=rpc(op='finish',prefix=tag+':',initial=i,final=f,**extra);assert'error'not in r and r['balanced']==valid,(tag,r);return r
 def flag(r,k):return next(t for t in r['sends']if t[0]==k)
 def job(tag,cursor):
  job=dict(run=cursor[1],frame=cursor[2],ticket=cursor[3],base=cursor[13:17],exponent=cursor[5:9])
  actual=rpc(op='exp-job',job=job,tag=tag+':job');assert'error'not in actual,actual;report=actual['report'];assert report['request']==cursor
  assert I(report['result'])==pow(I(job['base']),I(job['exponent']),MOD)
  return report['completion'],[dict(op='exp-job',job=job)],report['product_visits_by_width'],None
 def entry_args(mode,a,e,base,raw,ts,paid=0):
  if mode=='zero_exponent':return base+raw+[ts[1],ts[2],paid]
  if mode=='one_exponent':return base+raw+L(a)+ts+[paid]
  if mode=='base_bit':return base+raw+[a]+L(e)+ts+[paid]
  if mode=='power_two':return base+raw+[a.bit_length()-1,e]+ts+[paid]
  return base+raw+L(a)+L(e)+ts+[paid]
 def standalone(label,a,e,mode='begin',G=10000,h=2,undefined=False,abort=False):
  tag='good:'+label;run=100+len(good);frame=200+len(good);code=300+len(good);c=10;pc=1;S=2;raw=W(bytes([10,254 if undefined else 0]));base=[run,frame,code,c,pc,G,h,S];quote=10+50*((e.bit_length()+7)//8);ts=[0,0,0]
  initial=[[2,10,run,c,frame,code,pc,G,h,S,0]];history=[]
  if abort:
   name='opcode_exp_source_abort';args=base+L(e)+[0,0];active=G>=10 and 2<=h<=1024
   final=[[2,65536,run,c+1,frame,code,pc,0,h,S,0]]
   if active:initial.append(mem(3,frame,h-2,0,e));final.append(mem(3,frame,h-2,c,e))
  else:
   assert G>=quote and 2<=h<=1024;name='opcode_exp_'+mode;args=entry_args(mode,a,e,base,raw,ts)
   initial +=[mem(3,frame,h-2,0,e),[1,5,code,0,0,*raw]]
   result=pow(a,e,MOD);final=[[2,65536 if undefined else 0,run,c+1,frame,code,pc+1,0 if undefined else G-quote,h-1,S,0],mem(3,frame,h-2,c,result),[1,5,code,0,c,*raw]]
   if mode!='zero_exponent':initial.append(mem(3,frame,h-1,0,a));final.append(mem(3,frame,h-1,c,a))
  r=invoke(tag+':entry',name,args);history.append(dict(name=name,args=args));prods={};last=None
  if mode=='begin'and not abort:
   saved=flag(r,104);result,jh,prods,last=job(tag,flag(r,103));history+=jh;rr=invoke(tag+':resume','opcode_exp_resume',saved[1:]+result[4:]);history.append(dict(name='opcode_exp_resume',args=saved[1:]+result[4:]));assert flag(rr,2)==final[0]
  elif not abort:assert flag(r,2)==final[0]
  if abort or mode!='begin':assert not r['sites']and not any(x.startswith('integer_')for x in r['visits'])
  check=finish(tag,initial,final);record=dict(label=label,a=L(a),e=L(e),mode=mode,quote=quote,gas=G,initial=initial,final=final,history=history,products=prods,check=check);good.append(record);all_i.extend(initial);all_f.extend(final);print('CLOSED',label,check['total_visits'],prods,flush=True);return record

 def execute_pipeline(label,a,e,mode,G=10000,undefined=False):
  tag='good:pipeline_'+label;run=1000+len(good);frame=2000+len(good);codeid=3000+len(good)
  def push(v):return bytes([0x60,v])if v<=255 else bytes([0x7f])+v.to_bytes(32,'big')
  code=push(e)+push(a)+bytes([10,254 if undefined else 0]);S=len(code);hot=[2,code[0],run,1,frame,codeid,1,G,0,S,0];firsthot=hot[:];current={};pending={};initial=[];history=[]
  for k in range((S+31)//32):r=[1,5,codeid,k,0,*W(code[k*32:k*32+32])];current[(5,codeid,k)]=r;initial.append(r)
  for k in range(2):current[(3,frame,k)]=mem(3,frame,k,0,0)
  def get(ns,o,k):return current.get((ns,o,k),mem(ns,o,k,0,0))[:]
  def apply(r):
   receives=[tuple(t)for t in r['receives']if t[0]==1 and len(t)==9];sends=[tuple(t)for t in r['sends']if t[0]==1 and len(t)==9];ins=list((collections.Counter(receives)-collections.Counter(sends)).elements());outs=list((collections.Counter(sends)-collections.Counter(receives)).elements())
   for old in ins:
    old=list(old);key=tuple(old[1:4]);assert current[key]==old,(label,old,current.get(key));del current[key];pending[key]=old
   for new in outs:
    new=list(new);key=tuple(new[1:4]);assert key in pending,(label,new,pending);assert new[4]>pending[key][4];current[key]=new;del pending[key]
  for step in range(2):
   _,src,run,c,fr,cd,pc,gas,h,size,paid=hot;width=src-95;raw=get(5,codeid,pc//32);second=get(5,codeid,pc//32+1);old=get(3,frame,h)
   args=[run,frame,codeid,c,pc,gas,h,S]+raw[5:]+second[5:]+old[5:]+[raw[4],second[4],old[4],0,paid,src];name='opcode_family_push_variant_'+('1'if pc%32+width<=31 and pc+width<S else'2');r=invoke(tag+':push'+str(step),name,args);apply(r);history.append(dict(name=name,args=args));hot=flag(r,2)
  assert hot[1]==10 and hot[8]==2;_,_,run,c,fr,cd,pc,gas,h,size,paid=hot;raw=get(5,codeid,pc//32);baseRow=get(3,frame,1);expRow=get(3,frame,0);base=[run,frame,codeid,c,pc,gas,h,S];quote=10+50*((e.bit_length()+7)//8)
  name='opcode_exp_source_abort'if mode=='abort'else'opcode_exp_'+mode
  args=base+L(e)+[expRow[4],paid]if mode=='abort'else entry_args(mode,a,e,base,raw[5:],[baseRow[4],expRow[4],raw[4]],paid)
  r=invoke(tag+':entry',name,args);apply(r);history.append(dict(name=name,args=args));products={}
  if mode=='begin':
   saved=flag(r,104);result,jh,products,_=job(tag,flag(r,103));history+=jh;ra=saved[1:]+result[4:];r=invoke(tag+':resume','opcode_exp_resume',ra);apply(r);history.append(dict(name='opcode_exp_resume',args=ra))
  hot=flag(r,2);assert not pending
  if mode=='zero_exponent':assert get(3,frame,1)==baseRow
  if mode=='abort':
   assert get(3,frame,1)==baseRow and get(3,frame,0)[5:]==L(e)
   assert hot[6]==pc and hot[8]==2
  else:assert get(3,frame,0)[5:]==L(pow(a,e,MOD)) and hot[8]==1
  name='shared_fault'if hot[1]==65536 else'opcode_0_variant_1';args=[run,frame,codeid,hot[3],hot[6],hot[7],hot[8],S,paid];r=invoke(tag+':halt',name,args);history.append(dict(name=name,args=args));halt=flag(r,16);assert halt[4]==(2 if undefined or mode=='abort'else 0) and halt[5]==(0 if undefined or mode=='abort'else G-6-quote)
  dec=[run,frame,0,2,1000]
  for k in range(2):row=get(3,frame,k);dec +=[k,row[4],*row[5:]]
  invoke(tag+':declare','declare_scratch_3_2',dec);invoke(tag+':anchor','declare_anchor_3',[run,frame,2,2,1000]);initial +=[firsthot,[5,3,run,frame,2,1000]];final=[halt]+[r for(ns,o,k),r in current.items()if ns==5];check=finish(tag,initial,final);good.append(dict(label=label,code=code.hex(),mode=mode,a=L(a),e=L(e),quote=quote,history=history,initial=initial,final=final,products=products,check=check));all_i.extend(initial);all_f.extend(final);print('PIPELINE',label,check['total_visits'],flush=True)
 for label,a,e,mode,G,undefined in [('zero',MAX,0,'zero_exponent',10000,False),('one',MAX,1,'one_exponent',10000,False),('base_bit',1,MAX,'base_bit',10000,False),('pow2',1<<128,2,'power_two',10000,False),('even_large',2,256,'even_large_exponent',10000,False),('narrow',3,2,'begin',10000,False),('width_cross',1<<63,7,'begin',10000,False),('next_fault',MAX,3,'begin',10000,True),('base_abort',MAX,2,'abort',15,False),('dynamic_abort',7,1,'abort',65,False)]:execute_pipeline(label,a,e,mode,G,undefined)
 # Structural fast guards are matched to independent PUBLIC operands.
 def malformed_fast(label,mode,a,e):
  tag='bad:'+label;run,frame,code,c=7,8,9,10;raw=W(bytes([10,0]));base=[run,frame,code,c,1,10000,2,2];args=entry_args(mode,a,e,base,raw,[0,0,0]);r=rpc(op='run',name='opcode_exp_'+mode,args=args,tag=tag+':body')
  if 'error'in r:
   bad.append(dict(label=label,kind='local',error=r['error']));print('REJECT FAST LOCAL',label,flush=True);return
  initial=[[2,10,run,c,frame,code,1,10000,2,2,0],mem(3,frame,0,0,e),[1,5,code,0,0,*raw]]
  final=[[2,0,run,c+1,frame,code,2,10000-(10+50*((e.bit_length()+7)//8)),1,2,0],mem(3,frame,0,c,pow(a,e,MOD)),[1,5,code,0,c,*raw]]
  if mode!='zero_exponent':initial.append(mem(3,frame,1,0,a));final.append(mem(3,frame,1,c,a))
  q=finish(tag,initial,final,False);bad.append(dict(label=label,kind='port',check=q));print('REJECT FAST',label,flush=True)
 for label,mode,a,e in [('zero_e1','zero_exponent',7,1),('one_e2','one_exponent',7,2),('base_bit2','base_bit',2,2),('power_not_onehot','power_two',3,2),('power_e256','power_two',2,256),('odd_base_even_path','even_large_exponent',3,256)]:malformed_fast(label,mode,a,e)
 check=rpc(op='finish',prefix='good:',initial=all_i,final=all_f,frame_path='.local/bitz/arithmetic/evm-parent-exp-coordinator-pipeline-frames.json');assert check['balanced'];Path('.local/bitz/arithmetic/evm-parent-exp-coordinator-pipeline-report.json').write_text(json.dumps(dict(accepted=good,rejected=bad,check=check),indent=2)+'\n');print('SUMMARY',len(good),len(bad),check['total_visits'],flush=True);p.stdin.close()
