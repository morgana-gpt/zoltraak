import json,subprocess
from pathlib import Path
P=Path('.local/bitz/wide-rect-product');U=(1<<64)-1;B=1<<256
L=lambda n:[(n>>(64*i))&U for i in range(4)]
R=lambda w:[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
K=lambda w:(w['namespace'],w['owner'],w['index'])
p=subprocess.Popen([str(P/'server'),str(P/'closed-linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();s=p.stdout.readline();assert s,p.poll();return json.loads(s)
reports=[];all_i=[];all_f=[]
for serial,(q,m,Q,M,T)in enumerate([(1,32,7,B**31+177,9),(32,1,(B**32-1)//17,17,(B**32-1)%17)],1):
 tag=f'closed:{serial}:';run=8000+serial;frame=8100+serial;rom=8200+serial;clock=7;N=Q*M+T
 sources=[(0,N,q+m),(3,Q,q),(2,M,m),(4,T,m)]
 vals=[L(value>>(256*i))for _,value,length in sources for i in range(length)]
 current={(2,rom,i):dict(namespace=2,owner=rom,index=i,timestamp=0,value=v)for i,v in enumerate(vals)}
 initial_rom=[R(w)for w in current.values()];controls_i=[];controls_f=[];history=[];source_index=0
 for bank,_,length in sources:
  job=dict(run=run,token=clock-1,clock=clock,source_namespace=2,source_owner=rom,source_address=source_index*32,target_owner=frame,target_address=64*bank*32,byte_count=32*length,valid_bytes=32*length,memory=list(current.values()))
  x=ask(dict(op='copy',job=job,tag=tag+'copy'+str(bank)));assert'error'not in x,x;a=x['report'];controls_i.append(a['initial_cursor']);controls_f.append(a['completion']);clock=a['completion'][3]
  for w in a['final_memory']:current[K(w)]=w
  history.append(dict(kind='copy',job=job,report=a));source_index+=length
 job=dict(product=dict(run=run,frame=frame,clock=clock,digits_a=q,digits_b=m,bank_a=3,bank_b=2,bank_out=6,memory=[w for k,w in current.items()if k[:2]==(0,frame)]),numerator_bank=0,remainder_bank=4)
 x=ask(dict(op='rect-remainder',job=job,tag=tag+'remainder'));assert'error'not in x,x;a=x['report'];controls_i.extend([a['product_request'],a['request']]);controls_f.append(a['completion']);clock=a['completion'][10]
 for w in a['final_memory']:current[K(w)]=w
 history.append(dict(kind='certificate',job=job,report=a))
 keys=sorted(k[2]for k in current if k[:2]==(0,frame));cursor=0;closing=clock+1
 # Independent arithmetic values are final RAM promises, not outputs copied from the execution report.
 expected={64*bank+i:L(value>>(256*i))for bank,value,length in sources+[(6,Q*M,q+m)]for i in range(length)}
 for start in range(0,len(keys),8):
  batch=keys[start:start+8];args=[run,frame,cursor,512,closing]
  for key in batch:
   w=current[(0,frame,key)];value=expected[key];assert value==w['value'];args.extend([key,w['timestamp'],*value])
  name='declare_scratch_0_'+str(len(batch));x=ask(dict(op='run',name=name,args=args,tag=tag+'declare'+str(start)));assert'error'not in x,x;cursor=batch[-1]+1;history.append(dict(kind='declaration',name=name,args=args))
 x=ask(dict(op='run',name='declare_anchor_0',args=[run,frame,cursor,512,closing],tag=tag+'anchor'));assert'error'not in x,x
 initial=controls_i+initial_rom+[[5,0,run,frame,512,closing]];final=controls_f+[R(w)for k,w in sorted(current.items())if k[0]==2]
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert c.get('balanced'),c
 reports.append(dict(q=q,m=m,history=history,initial=initial,final=final,check=c));all_i.extend(initial);all_f.extend(final);print('CLOSED',q,m,c['total_visits'],flush=True)
c=ask(dict(op='finish',prefix='closed:',initial=all_i,final=all_f,frame_path=str(P/'closed-frames.json')));assert c.get('balanced'),c
bad=[]
for label in['ROM-value','final-completion','declaration-owner']:
 init=json.loads(json.dumps(all_i));final=json.loads(json.dumps(all_f))
 if label=='ROM-value':next(w for w in init if w[0:2]==[1,2])[5]^=1
 elif label=='final-completion':next(w for w in final if w[0]==133)[10]^=1
 else:next(w for w in init if w[0]==5)[3]^=1
 x=ask(dict(op='finish',prefix='closed:',initial=init,final=final));assert not x.get('balanced');bad.append(dict(label=label,check=x))
(P/'closed-report.json').write_text(json.dumps(dict(cases=reports,rejected=bad,check=c),indent=2));print('SUMMARY',len(reports),len(bad),c['total_visits'],flush=True)
p.stdin.close();p.wait()
