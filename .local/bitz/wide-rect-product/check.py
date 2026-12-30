import json,subprocess,random,copy
from pathlib import Path
P=Path('.local/bitz/wide-rect-product');U=(1<<64)-1;B=1<<256
L=lambda n:[(n>>(64*i))&U for i in range(4)];I=lambda a:sum(x<<(64*i)for i,x in enumerate(a))
R=lambda w:[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
p=subprocess.Popen([str(P/'server'),str(P/'linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1);print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();s=p.stdout.readline();assert s,p.poll();return json.loads(s)
rng=random.Random(132133);good=[];bad=[];all_i=[];all_f=[]
def make(q,m,Q,M,T,number=None,clock=10,frame=23):
 if number is None:number=Q*M+T
 memory=[]
 for bank,value,length in[(0,number,q+m),(3,Q,q),(2,M,m),(4,T,m),(6,rng.getrandbits(256*(q+m)),q+m)]:
  memory.extend(dict(namespace=0,owner=frame,index=64*bank+i,timestamp=1,value=L(value>>(256*i)))for i in range(length))
 return dict(product=dict(run=19,frame=frame,clock=clock,digits_a=q,digits_b=m,bank_a=3,bank_b=2,bank_out=6,memory=memory),numerator_bank=0,remainder_bank=4)
def case(label,q,m,Q,M,T,clock=10,frame=None,pure=False):
 serial=len(good)+1;job=make(q,m,Q,M,T,clock=clock,frame=frame or 200+serial);tag=f'good:{serial}:'
 x=ask(dict(op='rect'if pure else'rect-remainder',job=job['product']if pure else job,tag=tag));assert'error'not in x,(label,x)
 a=x['report'];expected=Q*M
 if pure:
  assert sum(I(w)<<(256*i)for i,w in enumerate(a['output_digits']))==expected
  initial=[a['request']]+[R(w)for w in a['initial_memory']]
  final=[a['completion']]+[R(w)for w in a['final_memory']]
  assert a['completion']==[131,19,job['product']['frame'],clock,q,m,3,2,6,clock+q*m+q+m]
 else:
  assert sum(I(w)<<(256*i)for i,w in enumerate(a['remainder_digits']))==T
  initial=[a['product_request'],a['request']]+[R(w)for w in a['initial_memory']]
  final=[a['completion']]+[R(w)for w in a['final_memory']]
  assert a['completion']==[133,19,job['product']['frame'],clock,m,0,3,2,4,6,clock+q*m+2*(q+m),q]
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert c.get('balanced'),c
 assert a['component_visits']['integer_mul256_wide']==q*m
 good.append(dict(label=label,pure=pure,job=job,report=a,initial=initial,final=final,check=c));all_i.extend(initial);all_f.extend(final);print('PASS',label,q,m,c['total_visits'],flush=True)
for q,m in[(1,1),(1,2),(2,1),(1,32),(32,1),(2,31),(31,2),(7,11),(11,7),(32,32)]:
 for kind in['random','max']:
  Q=rng.getrandbits(256*q)if kind=='random'else B**q-1
  M=max(1,rng.getrandbits(256*m))if kind=='random'else B**m-1
  T=rng.randrange(M)if kind=='random'else M-1
  case(kind+f'-{q}-{m}',q,m,Q,M,T)
case('M-one-N-zero',32,1,0,1,0)
case('leading-zero-M',3,7,41,17,16)
case('carry-through-upper',1,3,2,B**3-1,2)
case('initial-b32-m32',1,32,7,B**31+177,9)
case('initial-b32-m1',32,1,(B**32-1)//17,17,(B**32-1)%17)
case('full64-clock-owner',1,1,7,9,8,clock=U-5,frame=U-7)
case('pure-zero-factor',3,7,0,B**7-1,0,pure=True)
for label,job in[
 ('R-equals-M',make(3,1,4,17,17)),('R-larger-M',make(1,3,4,B**2, B**2+1)),
 ('M-zero',make(3,1,4,0,0)),('wrong-Q',make(2,1,12,17,7,number=11*17+7)),
 ('wrong-R',make(1,2,11,B+17,8,number=11*(B+17)+7)),
 ('lost-high-numerator',make(3,2,B**3-1,B**2-1,0,number=((B**3-1)*(B**2-1))%B**3)),
 ('clock-overflow',make(1,1,4,17,7,clock=U-3)),('N-alias-P',make(2,1,4,17,7)),
 ('Q-alias-M',make(2,1,4,17,7))]:
 if label=='N-alias-P':job['numerator_bank']=6
 if label=='Q-alias-M':job['product']['bank_a']=2
 x=ask(dict(op='rect-remainder',job=job,store=False));assert'error'in x,(label,x);bad.append(dict(label=label,error=x['error']))
a=good[6];tag='good:7:'
for label in['q','m','mode','N','M','R','product-start']:
 initial=copy.deepcopy(a['initial']);final=copy.deepcopy(a['final'])
 if label=='q':final[0][-1]^=1
 elif label=='m':final[0][4]^=1
 elif label=='mode':final[0][0]=128;final[0]=final[0][:-1]
 elif label=='product-start':initial[0][3]^=1
 else:next(w for w in initial if w[0]==1 and w[3]==64*{'N':0,'M':2,'R':4}[label])[5]^=1
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert not c.get('balanced'),label;bad.append(dict(label=label,check=c))
# Domain/alias checks remain actual local matrices, not merely coordinator filters.
for label,args in [('q0',[1,2,10,0,1,0,1,2]),('q33',[1,2,10,33,1,0,1,2]),('m0',[1,2,10,1,0,0,1,2]),('m33',[1,2,10,1,33,0,1,2]),('AB-alias',[1,2,10,1,1,0,0,2]),('output-alias',[1,2,10,1,1,0,1,0])]:
 x=ask(dict(op='run',name='wide_rect_begin',args=args,store=False));assert'error'in x,(label,x);bad.append(dict(label=label,error=x['error']))
def pack(q,m,c=0,t=0,e=0,h=0):return h|(q<<6)|(m<<12)|(c<<18)|(t<<24)|(e<<30)|(3<<36)|(2<<39)|(6<<42)
actual=[130,19,44,10,30]+[0]*8+[pack(1,1)]
product=(B-1)*(B-1);hint=L(product)+L(product>>256)
# Full 518-bit addition overflow is checked; all native product bits are retained.
x=ask(dict(op='run',name='wide_rect_term',args=[19,44,10,30]+[U]*8+[pack(1,1,h=63)]+[U]*8+[1,1]+hint,store=False));assert'error'in x,x;bad.append(dict(label='accumulator-overflow',error=x['error']))
for label,name,ctrl,args in[
 ('false-native-result','wide_rect_term',actual,actual[1:]+[U]*8+[1,1]+[hint[0]^1]+hint[1:]),
 ('early-column','wide_rect_column',actual,actual[1:]+[0]*4+[1]),
 ('terminal-carry','wide_rect_finish',[130,19,44,10,31]+[0]*4+[1,0,0,0]+[pack(1,1,c=1,t=1)], [19,44,10,31]+[0]*4+[1,0,0,0]+[pack(1,1,c=1,t=1)]+[0]*4+[1])]:
 x=ask(dict(op='run',name=name,args=args,tag='bad:'+label));assert'error'not in x,(label,x)
 initial=[ctrl]+[w for w in x['receives']if w[0]==1];final=[w for w in x['sends']if w[0]in(1,130,131)]
 c=ask(dict(op='finish',prefix='bad:'+label,initial=initial,final=final));assert not c.get('balanced'),label;bad.append(dict(label=label,check=c))
# Qualified begins bind the upper limit and protocol mode through the shared scan.
def cert_pack(q,m,index=0,mode=1,upper=None):
 if upper is None:upper=q+m-1
 return 2|(m<<2)|(index<<8)|(3<<17)|(2<<20)|(4<<23)|(6<<26)|(upper<<29)|(mode<<35)
actual=[127,19,44,10,30,cert_pack(1,2)]
for label,changed in [('shared-upper-limit',cert_pack(1,2,upper=3)),('shared-mode',cert_pack(1,2,mode=0))]:
 args=actual[1:5]+[changed]+L(7)+L(2)+L(3)+[1]*4
 x=ask(dict(op='run',name='wide_remainder_lower',args=args,tag='bad:'+label));assert'error'not in x,(label,x)
 c=ask(dict(op='finish',prefix='bad:'+label,initial=[actual]+[t for t in x['receives']if t[0]==1],final=x['sends']));assert not c.get('balanced'),label;bad.append(dict(label=label,check=c))
c=ask(dict(op='finish',prefix='good:',initial=all_i,final=all_f));assert c.get('balanced'),c
(P/'report.json').write_text(json.dumps(dict(accepted=good,rejected=bad,check=c),indent=2));print('SUMMARY',len(good),len(bad),c['total_visits'],flush=True)
p.stdin.close();p.wait()
