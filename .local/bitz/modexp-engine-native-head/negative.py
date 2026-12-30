import json,subprocess,copy
from pathlib import Path
P=Path('.local/bitz/modexp-engine-native-head');base=json.loads((P/'report.json').read_text())['accepted'][0]
p=subprocess.Popen([str(P/'server'),str(P/'linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True);print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();return json.loads(p.stdout.readline())
bad=[]
for label,names in [('missing-advice-write',['native_modexp_advice_both']),('missing-required-multiply',['native_modexp_square_multiply']),('missing-output-write',['native_modexp_output_ram']),('missing-native-product',['integer_mul256_wide'])]:
 tag='bad:'+label;x=ask(dict(op='modexp-engine',job=base['job'],tag=tag,compact=True));assert'error'not in x,x
 ask(dict(op='drop',tag=tag,names=names));c=ask(dict(op='finish',prefix=tag,initial=base['initial'],final=base['final']));assert not c.get('balanced');bad.append(dict(label=label,check=c))
for label,job in [('nonmonotone-descriptor',copy.deepcopy(base['job'])),('overflowing-view',copy.deepcopy(base['job'])),('nonzero-private-initial-view',copy.deepcopy(base['job']))]:
 if label=='nonmonotone-descriptor':job['descriptor_timestamp']=job['clock']
 elif label=='overflowing-view':job['source_address']=(1<<64)-1
 else:job['memory'].append(dict(namespace=0,owner=job['frame'],index=0,timestamp=0,value=[1,0,0,0]))
 x=ask(dict(op='modexp-engine',job=job,store=False,compact=True));assert'error'in x,(label,x);bad.append(dict(label=label,error=x['error']))
(P/'negative-report.json').write_text(json.dumps(bad,indent=2));print('NEGATIVES',len(bad),flush=True);p.stdin.close();p.wait()
