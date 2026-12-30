import json,subprocess,copy
from pathlib import Path
P=Path('.local/bitz/modexp-engine-status');U=(1<<64)-1
p=subprocess.Popen([str(P/'server'),str(P/'closed-linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1);print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();s=p.stdout.readline();assert s,p.poll();return json.loads(s)
R=lambda w:[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
reports=[];all_i=[];all_f=[]
for serial,(B,E,M,mLength,offset)in enumerate([(7,13,17,1,7),(7,3,(1<<256)+177,33,31),(0,0,17,65,3)],1):
 tag=f'closed:{serial}:';run=2000+serial;frame=2100+serial;owner=2200+serial;generation=2300+serial;gas=1000000
 payload=b''.join(n.to_bytes(32,'big')for n in[1,1,mLength])+bytes([B,E])+M.to_bytes(mLength,'big');raw=bytes(offset)+payload;raw+=bytes(-len(raw)%32)
 words=[dict(namespace=2,owner=owner,index=i//32,timestamp=0,value=[(int.from_bytes(raw[i:i+32],'big')>>(64*j))&U for j in range(4)])for i in range(0,len(raw),32)]
 args=[7,run,generation,frame,9,0,456,0,0,5,0,0]+[0]*4+[gas,owner,offset,len(payload),5,0,0,0,0,1,0]
 assert len(args)==27
 f=ask(dict(op='run',name='root_frame_call',args=args,tag=tag+'frame'));assert'error'not in f,f
 launch=next(t for t in f['sends']if t[0]==91);entry=next(t for t in f['receives']if t[0]==91)
 l=ask(dict(op='run',name='root_launch_native',args=launch[1:],tag=tag+'launch'));assert'error'not in l,l
 native=next(t for t in l['sends']if t[0]==30)
 job=dict(run=run,frame=frame,clock=10,gas=gas,source_namespace=2,source_owner=owner,source_address=offset,byte_count=len(payload),descriptor_timestamp=9,memory=words)
 x=ask(dict(op='modexp-engine',job=job,tag=tag+'engine',compact=True));assert'error'not in x,x;a=x['report'];assert a['request']==native;assert a['completion'][4]==0
 expected=pow(B,E,M).to_bytes(mLength,'big');assert bytes(a['output'])==expected
 h=ask(dict(op='run',name='root_halt_adapter',args=a['completion'][1:],tag=tag+'halt'));assert'error'not in h,h;result=next(t for t in h['sends']if t[0]==71);assert result[4]==0 and result[5]==gas-500
 closing=result[3]+1;actual={tuple(w[1:4]):w for w in f['sends']if w[0]==1}
 for w in a['final_memory']:actual[(w['namespace'],w['owner'],w['index'])]=R(w)
 history=[]
 for space,limit in[(0,512),(4,0x105)]:
  rows=sorted((t for k,t in actual.items()if k[:2]==(space,frame)),key=lambda t:t[3]);cursor=0
  for start in range(0,len(rows),8):
   batch=rows[start:start+8];args=[run,frame,cursor,limit,closing]
   for row in batch:args.extend([row[3],row[4],*row[5:9]])
   name=f'declare_scratch_{space}_{len(batch)}';d=ask(dict(op='run',name=name,args=args,tag=tag+f'declare{space}:{start}'));assert'error'not in d,d;cursor=batch[-1][3]+1;history.append(dict(name=name,args=args))
  args=[run,frame,cursor,limit,closing];d=ask(dict(op='run',name=f'declare_anchor_{space}',args=args,tag=tag+f'anchor{space}'));assert'error'not in d,d
 literal=[]
 for word in words:
  final=actual.get((2,owner,word['index']))
  if final is None:continue
  # Independent literal bytes determine101, not the engine report.
  args=[run,owner,word['index'],*word['value'],final[4]];d=ask(dict(op='run',name='root_input_declare',args=args,tag=tag+'input'+str(word['index'])));assert'error'not in d,d
  literal.append([101,2,run,owner,word['index'],*word['value']]);history.append(dict(name='root_input_declare',args=args))
 initial=[entry,[5,0,run,frame,512,closing],[5,4,run,frame,0x105,closing]]+literal;final=[result]
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert c.get('balanced'),c
 reports.append(dict(label=f'{B}^{E}mod{M}',job=job,expected_output=list(expected),report=a,initial=initial,final=final,history=history,check=c));all_i.extend(initial);all_f.extend(final);print('CLOSED',serial,c['total_visits'],flush=True)
c=ask(dict(op='finish',prefix='closed:',initial=all_i,final=all_f,frame_path=str(P/'closed-frames.json')));assert c.get('balanced'),c
bad=[]
for label in['literal-word','result-gas','result-size','scratch-demand']:
 initial=copy.deepcopy(all_i);final=copy.deepcopy(all_f)
 if label=='literal-word':next(t for t in initial if t[0]==101)[5]^=1
 elif label=='result-gas':final[0][5]^=1
 elif label=='result-size':final[0][9]^=1
 else:next(t for t in initial if t[0:2]==[5,0])[4]^=1
 x=ask(dict(op='finish',prefix='closed:',initial=initial,final=final));assert not x.get('balanced');bad.append(dict(label=label,check=x))
(P/'closed-report.json').write_text(json.dumps(dict(cases=reports,rejected=bad,check=c),indent=2));print('SUMMARY',len(reports),len(bad),c['total_visits'],flush=True)
p.stdin.close();p.wait()
