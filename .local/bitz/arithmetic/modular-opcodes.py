import json,subprocess,copy
from pathlib import Path
M=(1<<64)-1;N=(1<<256)-1
limbs=lambda x:[(x>>(64*i))&M for i in range(4)]
word=lambda b:limbs(int.from_bytes(b.ljust(32,b'\0'),'big'))
def mem(owner,k,t,v,ns=3):return[1,ns,owner,k,t,*limbs(v)]
def ctl(op,c=10,pc=1,G=100,h=3):return[2,op,1,c,100,200,pc,G,h,2,0]
with subprocess.Popen(['.local/bitz/arithmetic/server','.local/bitz/arithmetic/source.json'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)as p:
 ready=json.loads(p.stdout.readline());assert ready['ready'];print('READY',ready['components'],flush=True);good=[];bad=[];all_i=[];all_f=[]
 def rpc(**c):p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();return json.loads(p.stdout.readline())
 def run(n,a,tag,valid=True):
  r=rpc(op='run',name=n,args=a,tag=tag);assert('error'not in r)==valid,(tag,n,r);return r
 def finish(tag,i,f,valid=True):
  r=rpc(op='finish',prefix=tag+':',initial=i,final=f);assert'error'not in r and r['balanced']==valid,(tag,r);return r
 def body(tag,op,a,b,m,kind='wide',undefined=False,G=100,h=3,valid=True,alter=None):
  raw=word(bytes([op,0xfe if undefined else 0]));answer=0 if m<=1 else((a*b)if op==9 else a+b)%m;base=[1,100,200,10,1,G,h,2]
  if kind=='abort':name='opcode_family_modular_source_abort';args=base+[0,op];initial=[ctl(op,G=G,h=h)];final=[ctl(65536,c=11,pc=1,G=0,h=h)]
  elif kind=='fast':
   name='opcode_family_modular_small_modulus';args=base+raw+limbs(m)+[0,0,0,op];initial=[ctl(op,G=G,h=h),mem(100,h-3,0,m),[1,5,200,0,0,*raw]];final=[ctl(65536 if undefined else 0,c=11,pc=2,G=0 if undefined else G-8,h=h-2),mem(100,h-3,10,0),[1,5,200,0,10,*raw]]
  else:
   name='opcode_'+str(op)+('_next_fault'if undefined else'_variant_'+('2'if kind=='narrow'else'1'));args=base+raw+limbs(a)+limbs(b)+limbs(m)+limbs(answer)+[0]*5
   initial=[ctl(op,G=G,h=h),mem(100,h-1,0,a),mem(100,h-2,0,b),mem(100,h-3,0,m),[1,5,200,0,0,*raw]]
   final=[ctl(65536 if undefined else 0,c=11,pc=2,G=0 if undefined else G-8,h=h-2),mem(100,h-1,10,a),mem(100,h-2,10,b),mem(100,h-3,10,answer),[1,5,200,0,10,*raw]]
  if alter:alter(args,initial,final)
  r=run(name,args,tag+':body',valid)
  if not valid:bad.append(dict(label=tag,kind='local',error=r['error']));return
  c=finish(tag,initial,final)
  if kind in('fast','abort'):assert not r['sites']and not any(n.startswith('integer_')for n in r['visits'])
  good.append(dict(label=tag,args=args,name=name,check=c,sites=r['sites']));all_i.extend(initial);all_f.extend(final);print('CLOSED',tag,c['total_visits'],flush=True)
 for op in(8,9):
  body('positive_'+str(op)+'_narrow',op,M,M,M,kind='narrow')
  body('positive_'+str(op)+'_wide',op,N,N,N)
  body('positive_'+str(op)+'_cross64',op,1<<64,(1<<64)+3,(1<<65)+7)
  for m in(0,1):body('positive_'+str(op)+'_fast'+str(m),op,N,N,m,kind='fast')
  body('positive_'+str(op)+'_fast_nextfault',op,N,N,1,kind='fast',undefined=True)
  body('positive_'+str(op)+'_nextfault',op,N,N,N,undefined=True)
  body('positive_'+str(op)+'_abort_gas',op,N,N,N,kind='abort',G=7)
  body('positive_'+str(op)+'_abort_height',op,0,0,2,kind='abort',h=2)
  body('positive_'+str(op)+'_abort_excess_height',op,0,0,2,kind='abort',h=1025)
 # Local selection/time failures.
 body('negative_normal_small',8,1,2,1,valid=False)
 body('negative_normal_gas',8,1,2,3,G=7,valid=False)
 body('negative_abort_valid_source',9,1,2,3,kind='abort',valid=False)
 r=next(x for x in good if x['name']=='opcode_8_next_fault');a=r['args'][:];a[8:12]=word(bytes([8,0]));q=run('opcode_8_next_fault',a,'negative_defined_next:body',False);bad.append(dict(label='negative_defined_next',kind='local',error=q['error']))
 # Boundaries where structural ports, rather than local predicates, reject.
 for label,op,kind,a,b,m,change in [('wide_input_on_narrow',8,'narrow',1<<64,0,2,None),('small_path_modulus2',8,'fast',0,0,2,None),('wrong_private_remainder',9,'wide',N,N,N,24)]:
  tag='negative_'+label;raw=word(bytes([op,0]));answer=((a*b)if op==9 else a+b)%m
  base=[1,100,200,10,1,100,3,2];args=base+raw+(limbs(m)+[0,0,0,op]if kind=='fast'else limbs(a)+limbs(b)+limbs(m)+limbs(answer)+[0]*5)
  name='opcode_family_modular_small_modulus'if kind=='fast'else'opcode_'+str(op)+'_variant_'+('2'if kind=='narrow'else'1')
  if change is not None:args[change]^=1
  if kind=='fast':initial=[ctl(op),mem(100,0,0,m),[1,5,200,0,0,*raw]];final=[ctl(0,c=11,pc=2,G=92,h=1),mem(100,0,10,answer),[1,5,200,0,10,*raw]]
  else:initial=[ctl(op),mem(100,2,0,a),mem(100,1,0,b),mem(100,0,0,m),[1,5,200,0,0,*raw]];final=[ctl(0,c=11,pc=2,G=92,h=1),mem(100,2,10,a),mem(100,1,10,b),mem(100,0,10,answer),[1,5,200,0,10,*raw]]
  q=run(name,args,tag+':body');c=finish(tag,initial,final,False);bad.append(dict(label=tag,kind='port',check=c));print('REJECT PORT',tag,flush=True)
 # Reserved/discarded private bits never become wire labels or high limbs.
 base=next(x for x in good if x['name']=='opcode_8_variant_2');a=base['args'][:];a[13]=M;a[21]=M;a[25]=M;q=run(base['name'],a,'canonical_narrow:body');old=run(base['name'],base['args'],'canonical_reference:body');assert q['receives']==old['receives']and q['sends']==old['sends']
 check=rpc(op='finish',prefix='positive_',initial=all_i,final=all_f,frame_path='.local/bitz/arithmetic/evm-parent-modular-opcode-frames.json');assert check['balanced'];Path('.local/bitz/arithmetic/evm-parent-modular-opcode-report.json').write_text(json.dumps(dict(accepted=good,rejected=bad,canonical_private_hint=True,check=check),indent=2)+'\n');print('SUMMARY',len(good),len(bad),check['total_visits'],flush=True);p.stdin.close()
