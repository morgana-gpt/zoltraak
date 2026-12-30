import json,subprocess,collections
from pathlib import Path
M=(1<<64)-1;N=(1<<256)-1
limbs=lambda x:[(x>>(64*i))&M for i in range(4)]
word=lambda b:limbs(int.from_bytes(b.ljust(32,b'\0'),'big'))
def mem(ns,o,k,t,v):return[1,ns,o,k,t,*v]
def flag(r,f):return next(t for t in r['sends']if t[0]==f)
with subprocess.Popen(['.local/bitz/arithmetic/server','.local/bitz/arithmetic/source.json'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)as p:
 print(json.loads(p.stdout.readline())['components'],flush=True);reports=[];all_i=[];all_f=[]
 def rpc(**c):p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();line=p.stdout.readline();assert line,p.poll();r=json.loads(line);assert'error'not in r,(c.get('name'),r);return r
 def invoke(tag,n,a):return rpc(op='run',name=n,args=a,tag=tag)
 cases=[]
 for op in(8,9):cases +=[(op,'narrow',M,M,M,False),(op,'wide',N,N,N,False),(op,'fast0',N,N,0,False),(op,'fast1',N,N,1,False),(op,'nextfault',N,N,N,True),(op,'abort',N,N,N,False)]
 for ci,(op,mode,a,b,m,undefined)in enumerate(cases):
  label='pipeline_'+str(op)+'_'+mode;run=1000+ci;frame=2000+ci;codeid=3000+ci;G=16 if mode=='abort'else 1000
  def push(v):return bytes([0x60,v])if v<=255 else bytes([0x7f])+v.to_bytes(32,'big')
  code=push(m)+push(b)+push(a)+bytes([op,0xfe if undefined else 0]);S=len(code);initial_hot=[2,code[0],run,1,frame,codeid,1,G,0,S,0];hot=initial_hot[:];current={};initial=[];history=[]
  for i in range((S+31)//32):r=mem(5,codeid,i,0,word(code[32*i:32*i+32]));current[(5,codeid,i)]=r;initial.append(r)
  for i in range(3):current[(3,frame,i)]=mem(3,frame,i,0,[0]*4)
  def get(ns,o,k):return current.get((ns,o,k),mem(ns,o,k,0,[0]*4))[:]
  def apply(r):
   sends=[t for t in r['sends']if len(t)==9 and t[0]==1];receives=[t for t in r['receives']if len(t)==9 and t[0]==1];a=collections.Counter(map(tuple,receives));b=collections.Counter(map(tuple,sends));ins=list((a-b).elements());outs=list((b-a).elements())
   for old in ins:
    old=list(old);k=tuple(old[1:4]);assert current[k]==old,(label,old,current[k]);j=next(j for j,x in enumerate(outs)if tuple(x[1:4])==k);new=list(outs.pop(j));assert new[4]>old[4];current[k]=new
   assert not outs
  for step in range(3):
   src=hot[1];run,c,f,cd,pc,gas,h,size,paid=hot[2:];width=src-0x5f;raw=get(5,codeid,pc//32);second=get(5,codeid,pc//32+1);old=get(3,frame,h)
   args=[run,frame,codeid,c,pc,gas,h,S]+raw[5:]+second[5:]+old[5:]+[raw[4],second[4],old[4],0,paid,src];n='opcode_family_push_variant_'+('1'if pc%32+width<=31 and pc+width<S else'2');r=invoke(label+':push'+str(step),n,args);apply(r);history.append(dict(name=n,args=args,result=r));hot=flag(r,2)
  assert hot[1]==op and hot[8]==3
  run,c,f,cd,pc,gas,h,size,paid=hot[2:];raw=get(5,codeid,pc//32);av=get(3,frame,h-1);bv=get(3,frame,h-2);mv=get(3,frame,h-3);base=[run,frame,codeid,c,pc,gas,h,S];answer=0 if m<=1 else((a*b)if op==9 else a+b)%m
  if mode=='abort':name='opcode_family_modular_source_abort';args=base+[paid,op]
  elif m<=1:name='opcode_family_modular_small_modulus';args=base+raw[5:]+mv[5:]+[mv[4],raw[4],paid,op]
  else:name='opcode_'+str(op)+('_next_fault'if undefined else'_variant_'+('2'if mode=='narrow'else'1'));args=base+raw[5:]+av[5:]+bv[5:]+mv[5:]+limbs(answer)+[av[4],bv[4],mv[4],raw[4],paid]
  r=invoke(label+':operation',name,args);apply(r);history.append(dict(name=name,args=args,result=r));next_hot=flag(r,2)
  if m<=1:
   assert get(3,frame,2)[4]==av[4]and get(3,frame,1)[4]==bv[4];assert not r['sites']and not any(x.startswith('integer_')for x in r['visits'])
  if mode=='abort':assert all(get(3,frame,k)==old for k,old in[(0,mv),(1,bv),(2,av)])and not r['sites']
  else:assert get(3,frame,0)[5:]==limbs(answer)
  name='shared_fault'if next_hot[1]==65536 else'opcode_0_variant_1';args=[run,frame,codeid,next_hot[3],next_hot[6],next_hot[7],next_hot[8],S,paid];r=invoke(label+':halt',name,args);halt=flag(r,16);history.append(dict(name=name,args=args,result=r))
  assert halt[4]==int(undefined or mode=='abort')*2 and halt[5]==(0 if undefined or mode=='abort'else G-17)
  dec=[run,frame,0,3,1000]
  for k in range(3):r=get(3,frame,k);dec +=[k,r[4],*r[5:]]
  invoke(label+':declare','declare_scratch_3_3',dec);invoke(label+':anchor','declare_anchor_3',[run,frame,3,3,1000]);initial +=[initial_hot,[5,3,run,frame,3,1000]];final=[halt]+[r for (ns,o,k),r in current.items()if ns==5]
  c=rpc(op='finish',prefix=label+':',initial=initial,final=final);assert c['balanced'],(label,c);reports.append(dict(label=label,code=code.hex(),initial=initial,final=final,history=history,check=c));all_i.extend(initial);all_f.extend(final);print('CLOSED',label,c['total_visits'],flush=True)
 check=rpc(op='finish',prefix='pipeline_',initial=all_i,final=all_f,frame_path='.local/bitz/arithmetic/evm-parent-modular-pipeline-frames.json');assert check['balanced'];Path('.local/bitz/arithmetic/evm-parent-modular-pipeline-report.json').write_text(json.dumps(dict(cases=reports,check=check),indent=2)+'\n');print('SUMMARY',len(reports),check['total_visits'],flush=True);p.stdin.close()
