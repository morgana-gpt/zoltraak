import json,subprocess,random,copy
from pathlib import Path
M=(1<<64)-1
limbs=lambda x,n:[(x>>(64*i))&M for i in range(n)]
with subprocess.Popen(['.local/bitz/arithmetic/server','.local/bitz/arithmetic/source.json'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)as p:
 ready=json.loads(p.stdout.readline());assert ready['ready'];print('READY',ready['components'],flush=True);good=[];bad=[];all_i=[];all_f=[]
 def rpc(**c):p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();line=p.stdout.readline();assert line,p.poll();return json.loads(line)
 def run(name,args,tag,valid=True,**kwargs):
  r=rpc(op='run',name=name,args=args,tag=tag,**kwargs);assert('error'not in r)==valid,(tag,name,r);return r
 def finish(tag,i,f,valid=True):
  r=rpc(op='finish',prefix=tag,initial=i,final=f);assert'error'not in r and r['balanced']==valid,(tag,r);return r
 for bits in(64,256):
  N=(1<<bits)-1;h=1<<(bits-1)
  cases=[(N,N,N),(N,N,2),(N,N,0),(N,N,1),(h,h,h+1),(N,1,N)]
  if bits==256:cases +=[((1<<128)-1,(1<<128)+1,(1<<129)+123),(1<<64,1<<64,(1<<64)+1)]
  for mul in(False,True):
   op='mulmod'if mul else'addmod';name='integer_'+op+str(bits);n=bits//64
   for j,(a,b,m)in enumerate(cases):
    tag='pure_'+op+str(bits)+'_'+str(j);args=limbs(a,n)+limbs(b,n)+limbs(m,n);expected=0 if m<=1 else((a*b)if mul else(a+b))%m
    r=run(name,args,tag);assert r['outputs']==limbs(expected,n),(tag,r['outputs'],expected)
    receipt=[0,r['id'],*args,*limbs(expected,n)];c=finish(tag,[receipt],[]);good.append(dict(label=tag,bits=bits,multiply=mul,args=args,expected=r['outputs'],sites=r['sites'],check=c));all_i.append(receipt);print('PASS',tag,flush=True)
   # Correct-length malicious advice, including low-width modular-overflow.
   site='evm_'+op+str(bits)
   attacks=[]
   a,b,m=10,8,7;q=((a*b)if mul else(a+b))//m;rr=((a*b)if mul else(a+b))%m
   attacks +=[('wrong-q',a,b,m,q+1,rr),('noncanonical-r',a,b,m,q-1,rr+m),('small-q',N,N,1,1,0)]
   if mul:attacks +=[('high-reconstruction-overflow',0,0,2,1<<(2*bits-1),0),('prewrapped-product',N,N,N,0,1)]
   else:attacks +=[('prewrapped-sum',N,N,N,0,N-1)]
   for label,a,b,m,q,rr in attacks:
    tag='negative_'+op+str(bits)+'_'+label;advice=limbs(q,2*n if mul else n)+limbs(rr,n)
    r=run(name,limbs(a,n)+limbs(b,n)+limbs(m,n),tag,False,override_site=site,advice=advice,store=False);bad.append(dict(label=tag,error=r['error']));print('REJECT',tag,flush=True)
 combined=finish('pure_',all_i,[]);Path('.local/bitz/arithmetic/evm-parent-modular-helper-report.json').write_text(json.dumps(dict(accepted=good,rejected=bad,check=combined),indent=2)+'\n');print('SUMMARY',len(good),len(bad),combined['total_visits'],flush=True);p.stdin.close()
