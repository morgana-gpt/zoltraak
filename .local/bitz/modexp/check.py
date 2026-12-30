import json,subprocess,random,copy
from pathlib import Path
P=Path('.local/bitz/modexp');U=(1<<64)-1
p=subprocess.Popen([str(P/'server'),str(P/'source.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();s=p.stdout.readline();assert s,p.poll();return json.loads(s)
def rec(w):return[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
def limbs(n):return[(n>>(64*i))&U for i in range(4)]
def encode(b,e,m,base=b'',exponent=b'',modulus=b''):return b.to_bytes(32,'big')+e.to_bytes(32,'big')+m.to_bytes(32,'big')+base+exponent+modulus
def price(data):
 h=data[:96].ljust(96,b'\0');b,e,m=[int.from_bytes(h[i:i+32],'big')for i in (0,32,64)]
 if max(b,e,m)>1024:return(b,e,m),None
 head_size=min(e,32);offset=96+b;head=data[offset:offset+head_size].ljust(head_size,b'\0');v=int.from_bytes(head,'big')
 iteration=max(16*max(e-32,0)+max(v.bit_length()-1,0),1);maximum=max(b,m);w=(maximum+7)//8;C=16 if maximum<=32 else 2*w*w
 return(b,e,m),max(500,C*iteration)
accepted=[];rejected=[];all_i=[];all_f=[]
def case(label,data,offset=0,space=2,gas=U//(1<<32),length=None):
 j=len(accepted)+1;run=1000+j;frame=2000+j;owner=3000+j;clock=10
 if length is None:length=len(data)
 raw={}
 for i,x in enumerate(data):
  a=offset+i;key=a//32
  if key not in raw:raw[key]=bytearray([0xA7]*32)
  raw[key][a%32]=x
 memory=[dict(namespace=space,owner=owner,index=k,timestamp=1,value=limbs(int.from_bytes(v,'big')))for k,v in sorted(raw.items())]
 job=dict(run=run,frame=frame,clock=clock,gas=gas,source_namespace=space,source_owner=owner,source_address=offset,byte_count=length,descriptor_timestamp=1,memory=memory)
 r=ask(dict(op='modexp',job=job,tag='good:'+label));assert'error'not in r,(label,r)
 report=r['report'];blens,quote=price(data)
 if gas<500:expect=[16,run,frame,clock+1,2,0,0,0,0];touch={};desc=False
 else:
  touch={k:clock for k in range(offset//32,(offset+min(length,96)+31)//32)}if length else{};desc=True
  if quote is None:expect=[16,run,frame,clock+2,2,0,0,0,0]
  else:
   rel=96+blens[0];count=min(blens[1],32,max(length-rel,0));start=offset+rel
   if count:
    for k in range(start//32,(start+count+31)//32):touch[k]=clock+1
   expect=([16,run,frame,clock+2,2,0,0,0,0]if gas<quote else[122,run,frame,clock+2,gas-quote,space,owner,offset,length,*blens])
 assert report['completion']==expect,(label,report['completion'],expect,blens,quote)
 assert report['quoted_gas']==(quote if gas>=500 else None)
 before={tuple(rec(w)[1:4]):w for w in report['initial_memory']};after={tuple(rec(w)[1:4]):w for w in report['final_memory']}
 initial=[report['request']];final=[expect];source_by={w['index']:w for w in memory}
 for k,t in sorted(touch.items()):
  w=source_by.get(k,dict(namespace=space,owner=owner,index=k,timestamp=0,value=[0]*4));v=dict(w,timestamp=t)
  assert before[(space,owner,k)]==w and after[(space,owner,k)]==v,(label,k,before,after)
  initial.append(rec(w));final.append(rec(v))
 if desc:
  w=dict(namespace=4,owner=frame,index=256,timestamp=1,value=[owner,offset,length,space]);v=dict(w,timestamp=clock)
  assert before[(4,frame,256)]==w and after[(4,frame,256)]==v
  initial.append(rec(w));final.append(rec(v))
 assert len(before)==len(touch)+desc
 c=ask(dict(op='finish',prefix='good:'+label,initial=initial,final=final));assert c.get('balanced'),(label,c)
 accepted.append(dict(label=label,job=job,report=report,initial=initial,final=final,check=c));all_i.extend(initial);all_f.extend(final)
 print('PASS',label,c['total_visits'],quote,flush=True)
 return accepted[-1]
for off in range(32):
 case('full-'+str(off),encode(1,1,1,b'\x03',b'\x05',b'\x07'),offset=off,space=2 if off%2 else 0)
 case('short-'+str(off),bytes(94)+b'\x01',offset=off,gas=10000)
case('empty-max-offset',b'',offset=U,gas=500)
case('one-high-byte-cap',b'\x01',offset=31)
case('partial-31-base256',bytes(30)+b'\x01',offset=17,gas=2048)
case('full-cap-before-empty',encode(0,1025,0))
case('cap-base-1025',encode(1025,0,0))
case('cap-mod-high-limb',encode(0,0,(1<<64)+1))
case('gas-499-empty',b'',offset=U,gas=499)
case('quote-oog',encode(128,1,128,bytes(128),b'\x80'),gas=500)
case('quote-exact',encode(128,1,128,bytes(128),b'\x80'),gas=3584)
case('short-exp-zero-padding',encode(1,32,1,b'\x03',b'\x80'),gas=4080)
case('long-exp-zero-head',encode(0,33,0,exponent=bytes(33)),gas=500)
case('long-exp-full-head',encode(0,33,0,exponent=bytes([255])*33),gas=4336)
case('max-cap',encode(1024,1024,1024,bytes(1024),bytes([255])*1024,bytes(1024)),gas=(1<<32)-1)
case('offset-above-26bits',encode(1,1,1,b'\x03',b'\x05',b'\x07'),offset=(1<<40)+31)
case('offset-near-64-end',encode(1,1,1,b'\x03',b'\x05',b'\x07'),offset=U-99)
# Full descriptor may be huge; only actual header/prefix words are accessed.
case('huge-original-extent',encode(0,0,0),offset=0,length=(1<<63)+7,gas=500)
# Wrong packet and readonly endpoint cannot be coordinated away.
a=accepted[0]
for why,i,f in [('public-gas',a['initial'],copy.deepcopy(a['final'])),('source-byte',copy.deepcopy(a['initial']),a['final']),('descriptor',copy.deepcopy(a['initial']),a['final'])]:
 if why=='public-gas':f[0][4]^=1
 elif why=='source-byte':i[1][5]^=1
 else:i[-1][6]^=1
 c=ask(dict(op='finish',prefix='good:'+a['label'],initial=i,final=f));assert not c.get('balanced');rejected.append(dict(label=why,check=c))
for label,fields in [('extent-overflow',dict(source_address=U,byte_count=1)),('gas-not32',dict(gas=1<<32)),('namespace',dict(source_namespace=5))]:
 job=copy.deepcopy(a['job']);job.update(fields);r=ask(dict(op='modexp',job=job,tag='bad:'+label));assert'error'in r;rejected.append(dict(label=label,error=r['error']))
# The quote's hints are checked by the actual native full-product receipt.
a=next(x for x in accepted if x['label']=='quote-exact');j=a['job'];clock=j['clock']+1
mem={w['index']:w for w in j['memory']};address=j['source_address']+96+128
qargs=[j['run'],j['frame'],clock,j['gas'],j['source_namespace'],j['source_owner'],j['source_address'],j['byte_count'],128,1,128]
w=mem[address//32];qargs+=w['value']+[0]*4+[w['timestamp'],0]+[256,8304,3584]
for why,index in [('square',21),('cross',22),('raw-price',23),('active-timestamp',19)]:
 v=qargs[:];v[index]=clock if index==19 else v[index]^1
 tag='bad:'+why
 r=ask(dict(op='run',name='native_modexp_quote',args=v,tag=tag))
 if 'error'in r:rejected.append(dict(label=why,error=r['error']))
 else:
  cap=[121]+qargs[:11];initial=[cap,rec(w)];final=[a['report']['completion'],rec(dict(w,timestamp=clock))]
  c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert not c.get('balanced'),(why,c);rejected.append(dict(label=why,check=c))
for why,name,args in [('min-gas-valid','native_modexp_min_gas_failure',[1,2,10,500]),('quote-wrong-oog','native_modexp_quote_out_of_gas',qargs)]:
 r=ask(dict(op='run',name=name,args=args,tag='bad:'+why,store=False));assert'error'in r,(why,r);rejected.append(dict(label=why,error=r['error']))
a=next(x for x in accepted if x['label']=='cap-mod-high-limb');j=a['job'];tag='bad:cap-coordination'
r=ask(dict(op='modexp',job=j,tag=tag));assert'error'not in r
ask(dict(op='drop',tag=tag,names=['native_modexp_cap_failure']))
# Actual raw header has the high modulus limb1. Its replacement cap input
# canonicalizes that private hint, so the original120 fact remains unmatched.
raw=[j['run'],j['frame'],j['clock']+1,j['gas'],j['source_namespace'],j['source_owner'],j['source_address'],j['byte_count']]+limbs(0)+limbs(0)+limbs((1<<64)+1)
r=ask(dict(op='run',name='native_modexp_check_cap',args=raw,tag=tag+':replace'));assert'error'not in r
cap=next(t for t in r['sends']if t[0]==121)
c=ask(dict(op='finish',prefix=tag,initial=a['initial'],final=[cap]+a['final'][1:]));assert not c.get('balanced');rejected.append(dict(label='coordinated-cap-metadata',check=c))
c=ask(dict(op='finish',prefix='good:',initial=all_i,final=all_f,frame_path=str(P/'frames.json')));assert c.get('balanced'),c
(P/'report.json').write_text(json.dumps(dict(accepted=accepted,rejected=rejected,check=c),indent=2));print('SUMMARY',len(accepted),len(rejected),c['total_visits'],flush=True)
p.stdin.close();p.wait()
