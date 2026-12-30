import json,subprocess,random,copy
from pathlib import Path
P=Path('.local/bitz/wide-rect-product');U=(1<<64)-1;B=1<<256
L=lambda n:[(n>>(64*i))&U for i in range(4)]
I=lambda a:sum(x<<(64*i)for i,x in enumerate(a))
R=lambda w:[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
p=subprocess.Popen([str(P/'server'),str(P/'linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();s=p.stdout.readline();assert s,p.poll();return json.loads(s)
rng=random.Random(137128);good=[];bad=[];all_i=[];all_f=[]
def make(n,q,m,r,number=None,frame=23,clock=10,qbank=3):
 if number is None:number=q*m+r
 # Merge genuine shared input histories for the permitted quotient aliases.
 memory=[]
 for bank,value,length in[(0,number,2*n),(qbank,q,n),(2,m,n),(4,r,n),(6,rng.getrandbits(512*n),2*n)]:
  memory.extend(dict(namespace=0,owner=frame,index=64*bank+i,timestamp=1,value=L(value>>(256*i)))for i in range(length))
 unique={}
 for w in memory:
  if w["index"] in unique:assert unique[w["index"]]==w
  unique[w["index"]]=w
 return dict(product=dict(run=11,frame=frame,clock=clock,digits=n,bank_a=qbank,bank_b=2,bank_out=6,memory=list(unique.values())),numerator_bank=0,remainder_bank=4)
def case(label,n,q,m,r,clock=10,frame=None,qbank=3):
 serial=len(good)+1;job=make(n,q,m,r,frame=frame or 100+serial,clock=clock,qbank=qbank);tag=f'good:{serial}:'
 x=ask(dict(op='remainder',job=job,tag=tag));assert'error'not in x,(label,x)
 a=x['report'];assert sum(I(w)<<(256*i)for i,w in enumerate(a['remainder_digits']))==r
 initial=[a['product_request'],a['request']]+[R(w)for w in a['initial_memory']];final=[a['completion']]+[R(w)for w in a['final_memory']]
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert c.get('balanced'),c
 assert a['completion']==[128,11,job['product']['frame'],clock,n,0,qbank,2,4,6,clock+(n*(n+1)//2 if qbank==2 else n*n)+4*n]
 good.append(dict(label=label,job=job,report=a,initial=initial,final=final,check=c));all_i.extend(initial);all_f.extend(final)
 print('PASS',label,n,c['total_visits'],flush=True)
case('modulus-one-zero',1,0,1,0)
case('modulus-one-nonzero',2,B+99,1,0)
case('zero-remainder',2,B+33,3*B+7,0)
case('addition-carry',2,2,B**2-1,2)
case('maximum-quotient-modulus',3,B**3-1,B**3-1,B**3-2)
for n in[1,2,3,7,16,32]:
 m=max(1,rng.getrandbits(256*n));q=rng.getrandbits(256*n);r=rng.randrange(m);case('random-'+str(n),n,q,m,r)
case('leading-zero-modulus',7,99,17,16)
case('full-width-identities',1,37,91,90,frame=U-3,clock=U-5)
case('Q-alias-N',2,B+99,1,0,qbank=0)
case('Q-alias-R',2,2,3,2,qbank=4)
case('Q-alias-M-square',2,B+7,B+7,11,qbank=2)
for label,job in [
 ('R-equals-M',make(2,11,27,27)),('R-larger-M',make(2,11,27,28)),
 ('modulus-zero',make(2,11,0,0)),('incorrect-quotient',make(2,12,27,4,number=11*27+4)),
 ('incorrect-remainder',make(2,11,27,5,number=11*27+4)),
 ('truncated-high-numerator',make(2,B**2-1,B**2-1,0,number=((B**2-1)**2)%(B**2))),
 ('clock-overflow',make(1,1,2,1,clock=U-3)),
 ('N-alias-P',make(1,1,2,1)),('R-alias-M',make(1,1,2,1))]:
 if label=='N-alias-P':job['numerator_bank']=6
 if label=='R-alias-M':job['remainder_bank']=2
 x=ask(dict(op='remainder',job=job,store=False));assert'error'in x,(label,x);bad.append(dict(label=label,error=x['error']))
# Public endpoints must match the actual frames; host advice alone is not acceptance.
a=good[3]
for label in['numerator-value','modulus-value','remainder-value','completion-Q-bank','completion-start']:
 initial=copy.deepcopy(a['initial']);final=copy.deepcopy(a['final'])
 if label=='completion-Q-bank':final[0][6]^=1
 elif label=='completion-start':final[0][3]^=1
 else:
  bank={'numerator-value':0,'modulus-value':2,'remainder-value':4}[label]
  next(w for w in initial if w[0]==1 and w[3]==64*bank)[5]^=1
 c=ask(dict(op='finish',prefix='good:4:',initial=initial,final=final));assert not c.get('balanced'),label;bad.append(dict(label=label,check=c))
# A final carry is explicitly rejected even with otherwise consistent local inputs.
def pack(n,index=0,carry=0,cmp=0,N=0,Q=3,M=2,R=4,P_=6):return ((2*n-1)<<29)|carry|(cmp<<1)|(n<<2)|(index<<8)|(N<<14)|(Q<<17)|(M<<20)|(R<<23)|(P_<<26)
x=ask(dict(op='run',name='wide_remainder_finish_1',args=[11,99,10,30,pack(1,1,1)]+[U]*4+[1,1],store=False));assert'error'in x,x;bad.append(dict(label='high-addition-carry',error=x['error']))
# Canonical controls prevent switching upper carry, early finish or ignoring metadata high bits.
for label,name,actual,args in[
 ('wrong-carry-component','wide_remainder_upper_0',[127,11,99,10,30,pack(2,2,1)],[11,99,10,30,pack(2,2,1)]+[7,0,0,0]+[1,1]),
 ('early-final','wide_remainder_finish_0',[127,11,99,10,30,pack(2,2)],[11,99,10,30,pack(2,2)]+[7,0,0,0]+[1,1]),
 ('public-upper-metadata','wide_remainder_lower',[127,11,99,10,30,pack(2,0,0,1)|(1<<63)],[11,99,10,30,pack(2,0,0,1)]+L(7)+L(2)+L(3)+[1]*4)]:
 tag='bad:'+label;x=ask(dict(op='run',name=name,args=args,tag=tag));assert'error'not in x,(label,x)
 initial=[actual]+[t for t in x['receives']if t[0]==1];final=x['sends']
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert not c.get('balanced'),label;bad.append(dict(label=label,check=c))
# Removing the genuine product cannot be repaired by retaining a guessed completion.
x=ask(dict(op='drop',tag='good:1:',names=['wide_product_begin','wide_product_term','wide_product_column','wide_product_finish','integer_mul256_wide']));
c=ask(dict(op='finish',prefix='good:1:',initial=good[0]['initial'],final=good[0]['final']));assert not c.get('balanced');bad.append(dict(label='missing-actual-product',check=c))
# Restore this actual execution so the combined boundary also closes.
x=ask(dict(op='remainder',job=good[0]['job'],tag='good:1:'));assert'error'not in x
c=ask(dict(op='finish',prefix='good:',initial=all_i,final=all_f));assert c.get('balanced'),c
(P/'certificate-regression-report.json').write_text(json.dumps(dict(accepted=good,rejected=bad,check=c),indent=2));print('SUMMARY',len(good),len(bad),c['total_visits'],flush=True)
p.stdin.close();p.wait()
