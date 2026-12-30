import json,subprocess,random,copy
from pathlib import Path
P=Path('.local/bitz/wide-rect-product');U=(1<<64)-1;B=1<<256
p=subprocess.Popen([str(P/'server'),str(P/'linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();line=p.stdout.readline();assert line,p.poll();return json.loads(line)
def L(n):return[(n>>(64*i))&U for i in range(4)]
def I(ws):return sum(x<<(64*i)for i,x in enumerate(ws))
def rec(w):return[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
def packed(n,a,b,o,column=0,term=0,end=0,high=0):return high|(n<<6)|(column<<12)|(term<<18)|(end<<24)|(a<<30)|(b<<33)|(o<<36)
rng=random.Random(711265);accepted=[];bad=[];all_i=[];all_f=[]
def case(n,square,kind,clock=10,frame=None):
 serial=len(accepted)+1;frame=frame or 200+serial;run=U-serial if kind=='ids'else 100+serial;a=1;b=1 if square else 3;o=6
 A=0 if kind=='zero'else (1<<(256*n))-1 if kind in('max','ids')else rng.getrandbits(256*n)
 V=A if square else(1<<(256*n))-1 if kind=='max'else rng.getrandbits(256*n)
 mem=[dict(namespace=0,owner=frame,index=64*bank+i,timestamp=1,value=L(value>>(256*i)))for bank,value in([(a,A)]if square else[(a,A),(b,V)])for i in range(n)]
 # Output history is genuinely overwritten, not assumed zero.
 mem +=[dict(namespace=0,owner=frame,index=64*o+i,timestamp=2,value=L(rng.getrandbits(256)))for i in range(2*n)]
 job=dict(run=run,frame=frame,clock=clock,digits=n,bank_a=a,bank_b=b,bank_out=o,memory=mem)
 tag='good:'+str(serial);r=ask(dict(op='wide',job=job,tag=tag));assert'error'not in r,(n,square,kind,r)
 report=r['report'];expect=A*V;actual=sum(I(w)<<(256*i)for i,w in enumerate(report['output_digits']));assert actual==expect,(n,square,kind)
 terms=n*(n+1)//2 if square else n*n;assert report['component_visits']['integer_mul256_wide']==terms
 assert report['completion']==[125,run,frame,clock,n,a,b,o,clock+terms+2*n]
 init=[report['request']]+[rec(w)for w in report['initial_memory']];final=[report['completion']]+[rec(w)for w in report['final_memory']]
 check=ask(dict(op='finish',prefix=tag,initial=init,final=final));assert check.get('balanced'),check
 accepted.append(dict(label=f'{n}-{square}-{kind}',job=job,report=report,initial=init,final=final,check=check));all_i.extend(init);all_f.extend(final)
 print('PASS',n,square,kind,terms,check['total_visits'],flush=True)
for n in[1,2,3,4,7,16,32]:
 for square in[False,True]:
  for kind in['zero','max','random']:case(n,square,kind)
case(1,False,'ids',clock=U-3,frame=(1<<60)+17)
a=accepted[0]
for why,initial,final in [('output-value',a['initial'],copy.deepcopy(a['final'])),('output-bank-identity',a['initial'],copy.deepcopy(a['final'])),('source-value',copy.deepcopy(a['initial']),a['final'])]:
 if why=='output-value':next(t for t in final if t[0]==1 and t[3]==64*6)[5]^=1
 elif why=='output-bank-identity':final[0][7]^=1
 else:next(t for t in initial if t[0]==1 and t[3]==64)[5]^=1
 c=ask(dict(op='finish',prefix='good:1',initial=initial,final=final));assert not c.get('balanced');bad.append(dict(label=why,check=c))
for label,args in [('n0',[1,2,10,0,0,1,2]),('n33',[1,2,10,33,0,1,2]),('output-alias',[1,2,10,1,0,1,0])]:
 r=ask(dict(op='run',name='wide_product_begin',args=args,tag='bad:'+label,store=False));assert'error'in r,(label,r);bad.append(dict(label=label,error=r['error']))
# Honest-sized native product and an overflowing518-bit addition.
prod=((B-1)*(B-1));hint=L(prod)+L(prod>>256)
args=[1,2,10,10]+[U]*8+[packed(1,0,1,2,high=63)]+[U]*8+[1,1]+hint
r=ask(dict(op='run',name='wide_product_term',args=args,tag='bad:carry',store=False));assert'error'in r,r;bad.append(dict(label='carry518-overflow',error=r['error']))
# Wrong native hint leaves an ordinary call receipt unmatched.
old=[124,1,2,10,10]+[0]*8+[packed(1,0,1,2)]
args=old[1:]+[U]*8+[1,1]+[hint[0]^1]+hint[1:]
r=ask(dict(op='run',name='wide_product_term',args=args,tag='bad:hint'));assert'error'not in r,r
initial=[old,[1,0,2,0,1,*([U]*4)],[1,0,2,64,1,*([U]*4)]]
final=[t for t in r['sends']if t[0]in(1,124)]
c=ask(dict(op='finish',prefix='bad:hint',initial=initial,final=final));assert not c.get('balanced');bad.append(dict(label='native-result-hint',check=c))
# A column may retire only at end+1, not before its terms.
args=old[1:]+[0]*4+[0]
r=ask(dict(op='run',name='wide_product_column',args=args,tag='bad:early'));assert'error'not in r,r
c=ask(dict(op='finish',prefix='bad:early',initial=[old,[1,0,2,128,0,*([0]*4)]],final=r['sends']));assert not c.get('balanced');bad.append(dict(label='early-column-retirement',check=c))
# Final high carry is structurally0 in the receive; a real nonzero claim rejects.
last=[124,1,2,10,11]+[0]*4+[1,0,0,0]+[packed(1,0,1,2,column=1,term=1,end=0)]
r=ask(dict(op='run',name='wide_product_finish',args=last[1:]+[0]*4+[0],tag='bad:terminal'));assert'error'not in r,r
c=ask(dict(op='finish',prefix='bad:terminal',initial=[last,[1,0,2,129,0,*([0]*4)]],final=r['sends']));assert not c.get('balanced');bad.append(dict(label='terminal-carry',check=c))
# Public high packed bits do not canonicalize silently.
args=old[1:]+[U]*8+[1,1]+hint;r=ask(dict(op='run',name='wide_product_term',args=args,tag='bad:meta'));assert'error'not in r
falseold=old[:];falseold[13]|=1<<63
c=ask(dict(op='finish',prefix='bad:meta',initial=[falseold]+initial[1:],final=[t for t in r['sends']if t[0]in(1,124)]));assert not c.get('balanced');bad.append(dict(label='public-packed-upper-bits',check=c))
c=ask(dict(op='finish',prefix='good:',initial=all_i,final=all_f));assert c.get('balanced'),c
(P/'product-regression-report.json').write_text(json.dumps(dict(accepted=accepted,rejected=bad,check=c),indent=2));print('SUMMARY',len(accepted),len(bad),c['total_visits'],flush=True)
p.stdin.close();p.wait()
