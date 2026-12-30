import json,random,subprocess
from pathlib import Path
MASK=(1<<64)-1;MAX=(1<<256)-1
L=lambda x:[(x>>(64*i))&MASK for i in range(4)]
I=lambda a:sum(x<<(64*i)for i,x in enumerate(a))
with subprocess.Popen(['.local/bitz/arithmetic/server','.local/bitz/arithmetic/source.json'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)as p:
 ready=json.loads(p.stdout.readline());assert ready['ready'];print('READY',ready['components'],flush=True);good=[];bad=[]
 def ask(**c):p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();line=p.stdout.readline();assert line,p.poll();return json.loads(line)
 cases=[(0,2),(1,MAX),(3,2),(1<<63,7),(1<<100,3),(MAX,3),(3,255),(5,256),(3,1<<255),(3,MAX)]
 rng=random.Random(872512);cases +=[(rng.getrandbits(256),rng.randrange(2,256))for _ in range(8)]
 for index,(a,e)in enumerate(cases):
  tag='pure_'+str(index)+':';job=dict(run=100,frame=200+index,ticket=10,base=L(a),exponent=L(e));r=ask(op='exp-job',job=job,tag=tag);assert'error'not in r,r;report=r['report'];assert I(report['result'])==pow(a,e,1<<256),(index,a,e,report)
  assert report['exponent_bits']==e.bit_length()and report['exponent_set_bits']==e.bit_count();assert report['protocol_visits']==3*e.bit_length()+e.bit_count()-2
  close=ask(op='finish',prefix=tag,initial=[report['request']],final=[report['completion']]);assert close['balanced'],close;good.append(dict(base=str(a),exponent=str(e),report=report,check=close));print('CLOSED',index,close['total_visits'],report['product_visits_by_width'],flush=True)
 for why,fields in [('zero-exponent',dict(exponent=L(0))),('one-exponent',dict(exponent=L(1))),('zero-ticket',dict(ticket=0)),('unknown-field',dict(unexpected=1))]:
  job=dict(run=1,frame=2,ticket=10,base=L(3),exponent=L(2));job.update(fields);r=ask(op='exp-job',job=job,tag='bad:'+why);assert'error'in r,r;bad.append(dict(case=why,error=r['error']))
 Path('.local/bitz/arithmetic/evm-parent-exp-coordinator-report.json').write_text(json.dumps(dict(accepted=good,rejected=bad),indent=2)+'\n');print('SUMMARY',len(good),len(bad),sum(x['check']['total_visits']for x in good),flush=True);p.stdin.close()
