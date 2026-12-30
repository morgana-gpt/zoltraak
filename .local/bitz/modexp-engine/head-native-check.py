import json,random,subprocess
from pathlib import Path
P=Path('.local/bitz/modexp-engine');U=(1<<64)-1;B=1<<256;rng=random.Random(14)
L=lambda n:[n>>(64*i)&U for i in range(4)]
p=subprocess.Popen([str(P/'server'),str(P/'head-native-source.json')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True);print(p.stdout.readline().strip(),flush=True)
def ask(c):
 p.stdin.write(json.dumps(c)+'\n');p.stdin.flush();return json.loads(p.stdout.readline())
good=[];bad=[]
for s in range(256):
 frame=500+s;word=(1<<(255-s))|rng.getrandbits(255-s);aligned=word<<s;oldpack=1|(1<<16)|(7<<22);args=[13,frame,10,0,0,0,0,oldpack]+L(word)+[1,s]+L(aligned)
 tag='good:'+str(s)+':';x=ask(dict(op='run',name='native_modexp_exponent_head',args=args,tag=tag));assert'error'not in x,(s,x)
 initial=[[137,13,frame,10,0,0,0,0,oldpack],[1,0,frame,64,1,*L(word)]];final=[t for t in x['sends']if t[0]in(1,137)]
 assert next(t for t in final if t[0]==137)==[137,13,frame,11,*L(aligned<<1),((255-s)<<7)|(1<<16)|(7<<22)]
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert c.get('balanced'),(s,c)
 good.append(dict(shift=s,args=args,initial=initial,final=final,check=c))
a=good[127]
for label in['shift-too-small','shift-too-large','zero-head','wrong-aligned-low','public-bit-count','private-discarded-MSB']:
 args=a['args'][:];initial=json.loads(json.dumps(a['initial']));tag='bad:'+label
 if label=='shift-too-small':args[13]-=1
 elif label=='shift-too-large':args[13]+=1
 elif label=='zero-head':args[8:12]=[0]*4;initial[1][5:9]=[0]*4
 elif label=='wrong-aligned-low':args[14]^=1
 elif label=='private-discarded-MSB':args[17]^=1<<63
 x=ask(dict(op='run',name='native_modexp_exponent_head',args=args,tag=tag));assert'error'not in x,x;final=[t for t in x['sends']if t[0]in(1,137)]
 if label=='public-bit-count':next(t for t in final if t[0]==137)[8]^=1<<7
 c=ask(dict(op='finish',prefix=tag,initial=initial,final=final));assert c.get('balanced')==(label=='private-discarded-MSB'),(label,c);bad.append(dict(label=label,check=c))
(P/'head-native-report.json').write_text(json.dumps(dict(accepted=good,negatives=bad),indent=2));print('SUMMARY',len(good),len(bad),flush=True);p.stdin.close();p.wait()
