import json,subprocess,random
from pathlib import Path
P=Path('.local/bitz/wide-product');U=(1<<64)-1;B=1<<256
L=lambda n:[n>>(64*i)&U for i in range(4)]
R=lambda w:[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
K=lambda w:(w['namespace'],w['owner'],w['index'])
p=subprocess.Popen([str(P/'server'),str(P/'linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();l=p.stdout.readline();assert l,p.poll();return json.loads(l)
reports=[];all_i=[];all_f=[]
for serial,(n,square)in enumerate([(2,False),(3,True)],1):
 tag=f'closed:{serial}:';run=9000+serial;frame=9100+serial;rom=9200+serial;clock=7;a=1;b=1 if square else 3;o=6
 A=(1<<(256*n))-1;V=A if square else (1<<(256*n-1))+(1<<255)+177
 vals=[L(A>>(256*i))for i in range(n)]+([]if square else[L(V>>(256*i))for i in range(n)])
 current={(2,rom,i):dict(namespace=2,owner=rom,index=i,timestamp=0,value=w)for i,w in enumerate(vals)}
 initial_rom=[R(w)for w in current.values()];controls_i=[];controls_f=[];history=[]
 for bank,source_index in ([(a,0)]if square else[(a,0),(b,n)]):
  job=dict(run=run,token=clock-1,clock=clock,source_namespace=2,source_owner=rom,source_address=source_index*32,target_owner=frame,target_address=64*bank*32,byte_count=32*n,valid_bytes=32*n,memory=list(current.values()))
  r=ask(dict(op='copy',job=job,tag=tag+'copy'+str(bank)));assert'error'not in r,r;report=r['report'];controls_i.append(report['initial_cursor']);controls_f.append(report['completion']);clock=report['completion'][3]
  for w in report['final_memory']:current[K(w)]=w
  history.append(dict(kind='copy',job=job,report=report))
 job=dict(run=run,frame=frame,clock=clock,digits=n,bank_a=a,bank_b=b,bank_out=o,memory=[w for k,w in current.items()if k[:2]==(0,frame)])
 r=ask(dict(op='wide',job=job,tag=tag+'product'));assert'error'not in r,r;report=r['report'];controls_i.append(report['request']);controls_f.append(report['completion']);clock=report['completion'][-1]
 for w in report['final_memory']:current[K(w)]=w
 history.append(dict(kind='product',job=job,report=report))
 keys=sorted(k[2]for k in current if k[:2]==(0,frame));cursor=0;closing=clock+1;expected=A*V
 for start in range(0,len(keys),8):
  batch=keys[start:start+8];args=[run,frame,cursor,512,closing]
  for key in batch:
   w=current[(0,frame,key)];value=L(expected>>(256*(key-64*o)))if 64*o<=key<64*o+2*n else w['value'];assert value==w['value']
   args +=[key,w['timestamp'],*value]
  name='declare_scratch_0_'+str(len(batch));r=ask(dict(op='run',name=name,args=args,tag=tag+'declare'+str(start)));assert'error'not in r,r;cursor=batch[-1]+1;history.append(dict(kind='declaration',name=name,args=args))
 r=ask(dict(op='run',name='declare_anchor_0',args=[run,frame,cursor,512,closing],tag=tag+'anchor'));assert'error'not in r,r
 initial=controls_i+initial_rom+[[5,0,run,frame,512,closing]];final=controls_f+[R(w)for k,w in sorted(current.items())if k[0]==2]
 check=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert check.get('balanced'),check
 reports.append(dict(n=n,square=square,history=history,initial=initial,final=final,check=check));all_i.extend(initial);all_f.extend(final);print('CLOSED',n,square,check['total_visits'],flush=True)
check=ask(dict(op='finish',prefix='closed:',initial=all_i,final=all_f,frame_path=str(P/'closed-frames.json')));assert check.get('balanced'),check
(P/'closed-report.json').write_text(json.dumps(dict(cases=reports,check=check),indent=2));print('SUMMARY',len(reports),check['total_visits'],flush=True)
p.stdin.close();p.wait()
