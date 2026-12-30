import json,subprocess,copy,collections,shutil,sys
from pathlib import Path
MASK=(1<<256)-1;U64=(1<<64)-1
source=sys.argv[1]if len(sys.argv)>1 else'.local/bitz/arithmetic/source.json'
p=subprocess.Popen(['.local/bitz/arithmetic/server',source],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,bufsize=1)
print(p.stdout.readline().strip(),flush=True)
accepted=[];rejected=[];seq=0

def word(n):return[((n&MASK)>>(64*i))&U64 for i in range(4)]
def integer(v):return sum(x<<(64*i)for i,x in enumerate(v))
def signed256(n):return(n&MASK)-(1<<256)if(n&MASK)>>255 else n&MASK
def expected(op,n,d):
 if op in[5,7]:n,d=signed256(n),signed256(d)
 else:n,d=n&MASK,d&MASK
 if d==0:return 0
 q=abs(n)//abs(d)if op in[5,7]else n//d
 r=abs(n)%abs(d)if op in[5,7]else n%d
 return(((-r if n<0 else r)if op==7 else r)if op in[6,7]else(-q if(n<0)!=(d<0)else q))&MASK

def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();s=p.stdout.readline();assert s,p.poll();return json.loads(s)
def run(name,args,tag,valid=True,**kw):
 r=ask(dict(op='run',name=name,args=args,tag=tag,**kw));assert('error'not in r)==valid,(name,args,r);return r

def math_advice(op,n,d,narrow):
 if narrow:
  n,d=n&U64,d&U64
  if op in[5,7]:n=n-(1<<64)if n>>63 else n;d=d-(1<<64)if d>>63 else d
 else:
  n,d=(signed256(n),signed256(d))if op in[5,7]else(n&MASK,d&MASK)
 q,r=(divmod(abs(n),abs(d))if d else(0,0))
 return [q,r]if narrow else word(q)+word(r)
def bucket(op,d):
 d=abs(signed256(d))if op in[5,7]else d&MASK
 return max(1,(d.bit_length()+63)//64)
def name(op,narrow,d,b=None):return f'opcode_family_{"signed"if op in[5,7]else"unsigned"}_divmod_{64 if narrow else "bucket_"+str(b or bucket(op,d))}' 
def get(r,f):return next(t for t in r['sends']if t[0]==f)
def newcase():
 global seq
 seq+=1;return f'case{seq}',2000+seq,1000+seq,5000+seq

def window(op,n,d,narrow=False,mode='normal',label=None,boundary_valid=True,**settings):
 if mode=='normal'and not narrow and d&MASK==0:mode='zero'
 tag,runid,frame,code=newcase();label=label or f'{op}-{n}-{d}-{narrow}-{mode}'
 C=10;PC=settings.get('pc',1);gas=settings.get('gas',100);height=settings.get('height',2);size=settings.get('size',2);paid=777
 old=[settings.get('top_ts',1),settings.get('lower_ts',1),settings.get('code_ts',1)]
 codebyte=settings.get('next_byte',0x0c if mode in['next','optimistic-undefined']else 0)
 codewords=word(int.from_bytes(bytes([op,codebyte])+bytes(30),'big'))
 args=[runid,frame,code,C,PC,gas,height,size]+codewords+word(n)+word(d)+old+[settings.get('next_guess',U64),paid,settings.get('family',op)]+math_advice(op,n,d,narrow)
 body='opcode_family_divmod_next_fault'if mode=='next'else name(op,narrow,d,settings.get('bucket'))
 if mode=='source':args=[runid,frame,code,C,PC,gas,height,size,paid,op];body='opcode_family_divmod_source_fault'
 if mode=='zero':args=[runid,frame,code,C,PC,gas,height,size]+codewords+[old[1],old[2],settings.get('next_guess',U64),paid,op];body='opcode_family_divmod_zero'
 local_valid=settings.get('local_valid',True)
 if settings.get('mutate_args'):settings['mutate_args'](args)
 r=run(body,args,tag+':op',local_valid,**({'division_advice':settings['division_advice']}if'division_advice'in settings else{}))
 if not local_valid:
  rejected.append(dict(label=label,kind='matrix',error=r['error']));print('reject-local',label,flush=True);return
 control=get(r,2)
 fault=mode in['source','next','optimistic-undefined']
 h=run('shared_fault'if fault else'opcode_0_variant_1',[control[2],control[4],control[5],control[3],control[6],control[7],control[8],control[9],control[10]],tag+':halt')
 initial=[[2,settings.get('actual_opcode',op),runid,C,frame,code,PC,gas,height,size,paid]]
 status=2 if fault else 0;final=[[16,runid,frame,C+1,status,0 if fault else gas-5,0,0,0]]
 if mode!='source':
  if mode!='zero':
   initial +=[[1,3,frame,height-1,old[0],*word(settings.get('actual_n',n))]]
   final +=[[1,3,frame,height-1,C,*word(settings.get('actual_n',n))]]
  initial +=[[1,3,frame,height-2,old[1],*word(d)]]
  final +=[[1,3,frame,height-2,C,*word(expected(op,settings.get('actual_n',n),d))]]
  if PC<size:
   initial +=[[1,5,code,PC//32,old[2],*codewords]];final +=[[1,5,code,PC//32,C,*codewords]]
 result=ask(dict(op='finish',prefix=tag+':',initial=initial,final=final));assert'error'not in result and result['balanced']==boundary_valid,(label,result)
 v=result['visits']
 if boundary_valid:
  if mode in['source','zero']:assert not any(x.startswith('integer_')for x in v)
  else:
   assert v['integer_divrem64'if narrow else'integer_divrem256'if mode=='next'else'integer_divrem256_bucket_'+str(bucket(op,d))]==1
   assert v['integer_mul256_wide']==1 and 'integer_mul32' not in v
  accepted.append(dict(label=label,opcode=op,numerator=str(n),divisor=str(d),narrow=narrow,mode=mode,body=body,args=args,result=result,initial=initial,final=final))
  if label in['signed64-min-over-minus1','signed256-min-over-minus1','wide-unsigned','pooled-next-fault-5','cheap-source-fault-4']:
   pass # shutil.copyfile('.local/bitz/arithmetic/evm-division-bucket-current-frames.json','/tmp/evm-division-bucket-'+label+'-frames.json')
  print('pass',label,result['total_visits'],flush=True)
 else:rejected.append(dict(label=label,kind='boundary',result=result));print('reject-boundary',label,flush=True)

def pipeline(op,n,d,narrow,mode='normal',label='pipeline'):
 tag,runid,frame,code=newcase();startgas=10 if mode=='source'else 106;paid=0
 program=b'\x7f'+(d&MASK).to_bytes(32,'big')+b'\x7f'+(n&MASK).to_bytes(32,'big')+bytes([op,0x0c if mode=='next'else 0])
 raw=[word(int.from_bytes(program[i:i+32].ljust(32,b'\x00'),'big'))for i in range(0,len(program),32)]
 code_ts=[0]*len(raw);stack={};control=[2,0x7f,runid,8,frame,code,1,startgas,0,len(program),paid]
 initial=[control.copy(),[5,3,runid,frame,2,1000]]+[[1,5,code,i,0,*w]for i,w in enumerate(raw)]
 def apply(r):
  for t in r['sends']:
   if len(t)==9 and t[:2]==[1,3]:stack[t[3]]=t
   if len(t)==9 and t[:2]==[1,5]:code_ts[t[3]]=t[4]
  return r
 for i in range(2):
  index=control[6]//32;args=[runid,frame,code,control[3],control[6],control[7],control[8],len(program)]+raw[index]+raw[index+1]+[0]*4+[code_ts[index],code_ts[index+1],0,U64,paid,0x7f]
  control=get(apply(run('opcode_family_push_variant_2',args,tag+':push'+str(i))),2)
 assert control[1]==op and control[3]==10 and control[6]==67 and control[8]==2,control
 if mode=='source':args=[runid,frame,code,10,67,control[7],2,len(program),paid,op];body='opcode_family_divmod_source_fault'
 elif mode=='zero':args=[runid,frame,code,10,67,control[7],2,len(program)]+raw[2]+[stack[0][4],code_ts[2],U64,paid,op];body='opcode_family_divmod_zero'
 else:
  args=[runid,frame,code,10,67,control[7],2,len(program)]+raw[2]+word(n)+word(d)+[stack[1][4],stack[0][4],code_ts[2],U64,paid,op]+math_advice(op,n,d,narrow)
  body='opcode_family_divmod_next_fault'if mode=='next'else name(op,narrow,d)
 control=get(apply(run(body,args,tag+':division')),2)
 halt=get(run('shared_fault'if mode in['next','source']else'opcode_0_variant_1',[control[2],control[4],control[5],control[3],control[6],control[7],control[8],control[9],paid],tag+':halt'),16)
 actual=integer(stack[0][5:]);assert actual==((d&MASK)if mode=='source'else expected(op,n,d)),(label,actual,expected(op,n,d))
 run('declare_scratch_3_2',[runid,frame,0,2,1000]+[x for i in[0,1]for x in[i,stack[i][4],*stack[i][5:]]],tag+':declare')
 run('declare_anchor_3',[runid,frame,2,2,1000],tag+':anchor')
 final=[halt]+[[1,5,code,i,t,*w]for i,(t,w)in enumerate(zip(code_ts,raw))]
 result=ask(dict(op='finish',prefix=tag+':',initial=initial,final=final));assert result['balanced'],result
 if mode in['source','zero']:assert not any(x.startswith('integer_')for x in result['visits'])
 pass # shutil.copyfile('.local/bitz/arithmetic/evm-division-bucket-current-frames.json','/tmp/evm-division-bucket-'+label+'-frames.json')
 accepted.append(dict(label=label,opcode=op,numerator=str(n),divisor=str(d),narrow=narrow,mode=mode,result=result,initial=initial,final=final))
 print('PROGRAM',label,result['total_visits'],str(actual),flush=True)
try:
 for op in[4,6]:
  for j,(n,d)in enumerate([(17,5),(U64,2),(1<<63,1),(U64,0),(0,U64),(U64,U64),(1,U64)]):window(op,n,d,True,label=f'u64-{op}-{j}')
  window(op,(1<<255)+991,(1<<128)+17,label='wide-unsigned'if op==4 else'wide-modulo')
  window(op,(1<<255)+77,0,label=f'wide-zero-{op}')
 for op in[5,7]:
  pairs=[(-17,5),(17,-5),(-17,-5),(-(1<<63),-1),(-(1<<63),1),(-1,-(1<<63)),(1,0),(0,-1)]
  for j,(n,d)in enumerate(pairs):window(op,n,d,True,label='signed64-min-over-minus1'if op==5 and j==3 else f's64-{op}-{j}')
  wide=[(-17,5),(17,-5),(-17,-5),(-(1<<255),-1),(-(1<<255),1),(-1,-(1<<255)),(0,0),(123,0),(1<<63,-1)]
  for j,(n,d)in enumerate(wide):window(op,n,d,False,label='signed256-min-over-minus1'if op==5 and j==3 else f's256-{op}-{j}')
 for op in range(4,8):
  for j,(gas,height)in enumerate([(4,2),(100,1),(100,1025)]):window(op,17,5,mode='source',gas=gas,height=height,label=f'cheap-source-fault-{op}'if j==0 else f'source-fault-{op}-{j}')
  window(op,-17 if op in[5,7]else 17,5,mode='next',label=f'pooled-next-fault-{op}')
 window(4,17,5,True,size=1,code_ts=U64,label='EOF-inactive-code')
 window(5,-17,5,True,gas=5,height=1024,label='height1024-exact-gas')
 # Rejections check actual wrapper matrices, pure receipts and full bus boundaries.
 for label,settings in [('gas',dict(gas=4)),('underflow',dict(height=1)),('height',dict(height=1025)),('stale-top',dict(top_ts=10)),('stale-lower',dict(lower_ts=10)),('stale-code',dict(code_ts=10))]:window(4,17,5,True,label='bad-'+label,local_valid=False,**settings)
 window(4,17,5,mode='source',label='not-a-source-failure',local_valid=False)
 # A defined STOP cannot use completed-next-fault: override the code word after mode selection.
 window(5,-17,5,mode='next',label='defined-next-not-fault',local_valid=False,mutate_args=lambda a:a.__setitem__(11,5<<56))
 window(4,17,5,True,label='wrong-private-quotient',boundary_valid=False,mutate_args=lambda a:a.__setitem__(26,a[26]+1))
 window(6,17,5,True,label='wrong-unused-quotient',boundary_valid=False,mutate_args=lambda a:a.__setitem__(26,a[26]+1))
 window(4,17,5,False,label='wrong-general-remainder',boundary_valid=False,mutate_args=lambda a:a.__setitem__(30,a[30]+1))
 # Coordinated bad advice and private hints must not pass a merely modular product identity.
 window(4,0,2,True,label='mod64-overflow-advice',local_valid=False,mutate_args=lambda a:a.__setitem__(26,1<<63),division_advice=[1<<63,0])
 window(4,0,2,False,label='mod256-overflow-advice',local_valid=False,mutate_args=lambda a:a.__setitem__(29,1<<63),division_advice=[0,0,0,1<<63,0,0,0,0])
 window(6,5,5,True,label='remainder-bound-advice',local_valid=False,mutate_args=lambda a:(a.__setitem__(26,0),a.__setitem__(27,5)),division_advice=[0,5])
 window(4,1,0,True,label='zero-divisor-false-advice',local_valid=False,mutate_args=lambda a:a.__setitem__(26,1),division_advice=[1,0])
 window(4,(1<<64)+17,5,True,label='u64-upper-limb',boundary_valid=False)
 window(5,1<<63,-1,True,label='s64-positive-operand-outside-domain',boundary_valid=False)
 window(5,-17,5,True,label='s64-wrong-sign-padding',boundary_valid=False,actual_n=(-17)&U64)
 window(5,-17,5,True,label='pruned-private-high-and-selector',family=5|(1<<63),mutate_args=lambda a:a.__setitem__(15,0))
 window(4,17,5,True,label='wrong-source-family',boundary_valid=False,actual_opcode=5)
 window(4,17,5,True,mode='optimistic-undefined',label='undefined-needs-pessimistic',boundary_valid=False)
 # Real PUSH32 writes, operand reads and final declarations close every stack history.
 pipeline(4,U64,17,True,label='push32-udiv64')
 pipeline(6,U64,17,True,label='push32-umod64')
 pipeline(5,-(1<<63),-1,True,label='push32-sdiv64-min-minus1')
 pipeline(7,-(1<<63),-1,True,label='push32-smod64-min-minus1')
 pipeline(4,(1<<255)+991,(1<<128)+17,False,label='push32-udiv256')
 pipeline(5,-(1<<255),-1,False,label='push32-sdiv256-min-minus1')
 pipeline(4,17,5,True,mode='source',label='push32-source-fault-no-helper')
 pipeline(5,-17,5,False,mode='next',label='push32-completed-next-fault')
 for op in range(4,8):
  window(op,-(1<<255)+19 if op in[5,7]else(1<<255)+19,0,mode='zero',label=f'zero-divisor-{op}')
  pipeline(op,-(1<<255)+19 if op in[5,7]else(1<<255)+19,0,False,mode='zero',label=f'push32-zero-divisor-{op}')
 window(4,1<<200,0,mode='zero',size=1,code_ts=U64,label='zero-divisor-EOF')
 window(7,-(1<<255),0,mode='next',label='zero-divisor-next-fault-general')
 window(4,17,0,mode='zero',next_byte=0x0c,label='zero-fast-defined-successor',local_valid=False)
 window(4,17,0,mode='zero',gas=4,label='zero-fast-gas-failure',local_valid=False)
 window(4,17,0,mode='zero',height=1,label='zero-fast-underflow',local_valid=False)
 window(4,17,0,mode='zero',lower_ts=10,label='zero-fast-stale-divisor',local_valid=False)
 window(4,17,5,mode='zero',label='zero-fast-actual-nonzero-divisor',boundary_valid=False)
 # Clock/PC capacity checks for all three distinct constructors.
 window(4,17,5,True,label='normal-clock-zero',local_valid=False,mutate_args=lambda a:a.__setitem__(3,0))
 window(4,17,5,True,label='normal-clock-wrap',local_valid=False,mutate_args=lambda a:a.__setitem__(3,U64))
 window(4,17,5,True,label='normal-PC-wrap',local_valid=False,mutate_args=lambda a:a.__setitem__(4,U64))
 window(4,17,5,mode='source',gas=4,label='abort-clock-zero',local_valid=False,mutate_args=lambda a:a.__setitem__(3,0))
 window(4,17,5,mode='source',gas=4,label='abort-clock-wrap',local_valid=False,mutate_args=lambda a:a.__setitem__(3,U64))
 window(4,17,0,mode='zero',label='zero-clock-wrap',local_valid=False,mutate_args=lambda a:a.__setitem__(3,U64))
 window(4,17,0,mode='zero',label='zero-PC-wrap',local_valid=False,mutate_args=lambda a:a.__setitem__(4,U64))
 # Every physical magnitude bucket, quotient/remainder/sign, and bounded positive quotient.
 for k in range(1,5):
  for op in range(4,8):
   d=(1<<(64*(k-1)))+7
   n=MASK if op in[4,6]else -(1<<255)
   window(op,n,-d if op in[5,7]else d,label=f'bucket{k}-opcode{op}')
  for op in[4,5]:pipeline(op,(1<<255)-19 if op==4 else -(1<<255),-(1<<(64*(k-1)))if op==5 else(1<<(64*(k-1))),False,label=f'push32-bucket{k}-opcode{op}')
 for k in[2,3,4]:window(5,-(1<<255),-(1<<(64*(k-1))),label=f'positive-bounded-quotient-bucket{k}')
 # Wrong interval must reject even with zero numerator and hints matching total helper zero.
 for k,d in[(2,5),(4,5),(1,(1<<64)+5),(2,(1<<128)+9),(3,(1<<192)+11)]:
  window(4,0,d,bucket=k,label=f'wrong-bucket{k}-d{d}',local_valid=False)
 window(5,0,-5,bucket=4,label='signed-raw-high-is-not-magnitude-bucket',local_valid=False)
 # Structurally padded but unused receipt outputs still cannot be forged.
 window(4,17,5,label='padded-remainder-word',boundary_valid=False,mutate_args=lambda a:a.__setitem__(31,1))
 window(6,(1<<255)+19,1<<192,label='padded-quotient-word',boundary_valid=False,mutate_args=lambda a:a.__setitem__(27,1))
 # All bucket products reject low256-only reconstruction, and r=D.
 for k in range(1,5):
  d=2<<(64*(k-1))
  q=1<<(255-64*(k-1))
  bad=word(q)+[0]*4
  window(4,0,d,label=f'bucket{k}-overflow320',local_valid=False,division_advice=bad,mutate_args=lambda a,bad=bad:a.__setitem__(slice(26,34),bad))
  bad=[0]*4+word(d)
  window(6,d,d,label=f'bucket{k}-remainder-equals-divisor',local_valid=False,division_advice=bad,mutate_args=lambda a,bad=bad:a.__setitem__(slice(26,34),bad))
 Path('.local/bitz/arithmetic/evm-division-bucket-report.json').write_text(json.dumps(dict(source=source,accepted=accepted,rejected=rejected),indent=2))
finally:p.stdin.close();p.wait()
print('SUMMARY',len(accepted),'accepted',len(rejected),'rejected',flush=True)
