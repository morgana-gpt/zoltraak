import json,subprocess
from pathlib import Path
U=(1<<64)-1;MASK=(1<<256)-1
p=subprocess.Popen(['.local/bitz/arithmetic/server','.local/bitz/arithmetic/source.json'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
def ask(c):p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();return json.loads(p.stdout.readline())
def words(n):return[(n>>(64*i))&U for i in range(4)]
a=[];bad=[];serial=0
try:
 for k in range(1,5):
  ds=[0,1<<(64*(k-1)),(1<<(64*k))-1]+[1<<(64*(j-1))for j in range(1,5)if j!=k]
  if k<4:ds.append((1<<(64*(k-1)))+(3<<(64*k)))
  for n in[0,MASK,17+(1<<64)+(2<<128)+(3<<192),1<<255]:
   for d in ds:
    serial+=1;tag='helper'+str(serial);name='integer_divrem256_bucket_'+str(k);args=words(n)+words(d)
    valid=(d>>(64*(k-1)))&U!=0 and d>>(64*k)==0
    q,r=divmod(n,d)if valid else(0,0);expected=words(q)+words(r)
    run=ask(dict(op='run',name=name,args=args,tag=tag));assert'error'not in run,run;assert run['outputs']==expected,(k,n,d,run)
    receipt=next(t for t in run['receives']if t[0]==0 and t[1]==run['id'] and len(t)==18);assert receipt[2:]==args+expected
    done=ask(dict(op='finish',prefix=tag,initial=[receipt],final=[]));assert done['balanced'],done
    assert done['total_visits']==2
    a.append(dict(bucket=k,n=str(n),d=str(d),in_domain=valid,result=expected,visits=done['total_visits']))
  for why in['overflow320','remainder_ge','invalid_domain_nonzero']:
   serial+=1;tag='badhelper'+str(serial);d=2<<(64*(k-1));n=0
   fake=words(1<<(255-64*(k-1)))+[0]*4 if why=='overflow320'else[0]*4+words(d)
   if why=='invalid_domain_nonzero':d=0;fake=words(1)+[0]*4
   run=ask(dict(op='run',name='integer_divrem256_bucket_'+str(k),args=words(n)+words(d),division_advice=fake,tag=tag));assert'error'in run,(k,why,run)
   bad.append(dict(bucket=k,case=why,error=run['error']))
 Path('.local/bitz/arithmetic/evm-division-bucket-helper-report.json').write_text(json.dumps(dict(accepted=a,rejected=bad),indent=2))
 print('SUMMARY',len(a),'accepted',len(bad),'rejected',flush=True)
finally:p.stdin.close();p.wait()
