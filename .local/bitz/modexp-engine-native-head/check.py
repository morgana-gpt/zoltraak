import json,subprocess,random,csv,copy
from pathlib import Path
P=Path('.local/bitz/modexp-engine-native-head');U=(1<<64)-1;U32=(1<<32)-1
p=subprocess.Popen([str(P/'server'),str(P/'linked.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1);print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();s=p.stdout.readline();assert s,p.poll();return json.loads(s)
R=lambda w:[1,w['namespace'],w['owner'],w['index'],w['timestamp'],*w['value']]
def memory(data,offset,space,owner):
 words={}
 for i,byte in enumerate(data):
  address=offset+i;word=words.setdefault(address//32,bytearray(32));word[address%32]=byte
 return[dict(namespace=space,owner=owner,index=index,timestamp=0,value=[(int.from_bytes(word,'big')>>(64*i))&U for i in range(4)])for index,word in words.items()]
def quote(b,e,m,data):
 head=data[96+b:96+b+min(e,32)].ljust(min(e,32),b'\0')
 iterations=max(16*max(e-32,0)+max(int.from_bytes(head,'big').bit_length()-1,0),1)
 maximum=max(b,m);words=(maximum+7)//8;cost=16 if maximum<=32 else 2*words*words
 return max(500,cost*iterations)
rng=random.Random(134140);good=[];bad=[];all_i=[];all_f=[]
def case(label,B,E,M,b=None,e=None,m=None,offset=0,trim=None,declared=None,gas=U32,clock=10):
 b=b if b is not None else max(1,(B.bit_length()+7)//8);e=e if e is not None else max(1,(E.bit_length()+7)//8);m=m if m is not None else max(1,(M.bit_length()+7)//8)
 payload=b''.join(length.to_bytes(32,'big')for length in[b,e,m])+B.to_bytes(b,'big')+E.to_bytes(e,'big')+M.to_bytes(m,'big')
 if trim is not None:payload=payload[:trim]
 total=len(payload)if declared is None else declared
 serial=len(good)+1;owner=9000+serial;frame=9100+serial
 job=dict(run=100+serial,frame=frame,clock=clock,gas=gas,source_namespace=2,source_owner=owner,source_address=offset,byte_count=total,descriptor_timestamp=0,memory=memory(payload,offset,2,owner))
 tag=f'good:{serial}:';x=ask(dict(op='modexp-engine',job=job,tag=tag,compact=True));assert'error'not in x,(label,x)
 a=x['report'];price=quote(b,e,m,payload)
 original=(payload+b'\0'*(96+b+e+m))
 actualB=int.from_bytes(original[96:96+b],'big');actualE=int.from_bytes(original[96+b:96+b+e],'big');actualM=int.from_bytes(original[96+b+e:96+b+e+m],'big')
 failed=gas<500 or max(b,e,m)>1024 or gas<price
 expected=b''if failed or m==0 else (pow(actualB,actualE,actualM)if actualM else 0).to_bytes(m,'big')
 assert bytes(a['output'])==expected,(label,actualB,actualE,actualM,bytes(a['output']).hex(),expected.hex())
 assert a['completion'][4]==(2 if failed else 1),(label,a['completion'])
 assert a['completion'][5]==(0 if failed else gas-price),(label,a['completion'][5],price)
 initial=[a['request']]+[R(w)for w in a['initial_memory']];final=[a['completion']]+[R(w)for w in a['final_memory']]
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert c.get('balanced'),(label,c)
 good.append(dict(label=label,job=job,expected_output=list(expected),report=a,initial=initial,final=final,check=c));all_i.extend(initial);all_f.extend(final)
 print('PASS',label,len(expected),c['total_visits'],a['completion'][5],flush=True)
for label,B,E,M in [('normal',7,13,17),('M0-before-E0',0,0,0),('M1-before-E0',0,0,1),('E0-before-B0',0,0,17),('B0-positive-E',0,13,17),('B1-positive-E',1,13,17),('E1',9,1,17),('E2',9,2,17),('reduced-zero',34,11,17),('reduced-one',35,11,17)]:case(label,B,E,M,offset=7)
for m in[1,2,31,32,33,63,64,65,127,255,1023,1024]:
 M=(1<<(8*m-1))+177 if m>1 else 193;case('output-length-'+str(m),7,3,M,m=m,offset=31)
for b,m in[(32,32),(1024,1),(1024,1024),(257,513),(513,257)]:
 B=rng.getrandbits(8*b-1);M=max(2,rng.getrandbits(8*m-1));case(f'width-{b}-{m}',B,5,M,b=b,m=m,offset=17)
case('leading-zero-values',7,13,17,b=1024,e=64,m=1024,offset=3)
case('exponent-256-bits',7,1<<255,17,e=32,offset=13)
case('exponent-next-word',7,1<<256,17,e=33,offset=31)
case('exponent-zero-middle-word',7,(1<<512)+13,17,e=65)
case('exponent-full-8192-bits',7,1<<8191,17,e=1024,offset=7)
case('large-declared-zero-exponent',0,0,17,b=1024,e=1024,m=1024,offset=11)
case('large-declared-base-one',1,(1<<8192)-1,(1<<8191)+177,b=1024,e=1024,m=1024,offset=29)
case('large-M-one',777,(1<<8192)-1,1,b=1024,e=1024,m=1024,offset=1)
case('truncated-modulus',7,13,17,trim=98,offset=31)
case('truncated-exponent',7,13,17,trim=97,offset=31)
case('empty-input',0,0,0,b=0,e=0,m=0,trim=0,offset=U)
case('full64-near-end',7,13,17,offset=U-99)
case('huge-original-view',7,13,17,offset=5,declared=1<<40)
case('gas-minimum-failure',7,13,17,gas=499)
case('exact-gas',7,13,17,gas=500)
case('quote-OOG',7,1<<255,17,e=32,gas=1000)
# The cap applies before the zero-output shortcut.
case('oversized-base-empty-output',0,0,0,b=1025,e=0,m=0)
# Public output/gas, actual input bytes and descriptor claims must match all frames.
a=good[0]
for label in['output-byte','gas','output-offset','descriptor-owner','input-byte']:
 initial=copy.deepcopy(a['initial']);final=copy.deepcopy(a['final'])
 if label=='output-byte':next(t for t in final if t[0:2]==[1,0]and t[3]==320)[5]^=1
 elif label=='gas':final[0][5]^=1
 elif label=='output-offset':final[0][7]^=1
 elif label=='descriptor-owner':next(t for t in initial if t[0:2]==[1,4])[5]^=1
 else:next(t for t in initial if t[0:2]==[1,2])[5]^=1
 c=ask(dict(op='finish',prefix='good:1:',initial=initial,final=final));assert not c.get('balanced');bad.append(dict(label=label,check=c))
c=ask(dict(op='finish',prefix='good:',initial=all_i,final=all_f));assert c.get('balanced'),c
(P/'report.json').write_text(json.dumps(dict(accepted=good,rejected=bad,check=c),indent=2));print('SUMMARY',len(good),len(bad),c['total_visits'],flush=True)
p.stdin.close();p.wait()
