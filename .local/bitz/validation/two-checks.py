import json,subprocess,shutil
from pathlib import Path
D=Path('.local/bitz/validation');tool=Path('target/release/mul256-proof');out=[]
def check(label,args,expected):
 r=subprocess.run([str(tool),*map(str,args)],capture_output=True,text=True,env=dict(__import__('os').environ,RAYON_NUM_THREADS='1'))
 assert(r.returncode==0)==expected,(label,r.stdout,r.stderr)
 out.append(dict(label=label,accepted=r.returncode==0,output=r.stdout.strip(),error=r.stderr.strip()))
check('reverify17',['verify',D/'two-proof-17'],True)
check('reverify-keccak',['verify',D/'two-proof-3'],True)
check('old-one-check-rejected',['verify',D/'proof-3'],False)
source=D/'two-proof-3';proof=(source/'proof.bin').read_bytes();start=proof.index(b'Mul256-2check-v1');b=2;k=8;s=4
part=16*((1<<s)+k*(2*s+k+1)+4*b+3+2*k+1)
for label,alter in [('version-marker',lambda p:p[:start]+bytes([p[start]^1])+p[start+1:]),('drop-second-reduction',lambda p:p[:start+16+part]+p[start+16+2*part:]),('second-terminal',lambda p:p[:start+16+2*part-16]+bytes([p[start+16+2*part-16]^1])+p[start+16+2*part-15:]),('corrupt-byte',lambda p:p[:-1]+bytes([p[-1]^1]))]:
 path=D/('malformed-'+label);path.mkdir(exist_ok=True)
 for name in ['program.json','statement.json','header.json']:shutil.copyfile(source/name,path/name)
 (path/'proof.bin').write_bytes(alter(proof));check(label,['verify',path],False)
 path=D/'malformed-public-result'
path.mkdir(exist_ok=True)
for name in ['program.json','header.json','proof.bin']:shutil.copyfile(source/name,path/name)
st=json.load(open(source/'statement.json'));st['public_input'][12]^=1;(path/'statement.json').write_text(json.dumps(st));check('public-high-result',['verify',path],False)
for field in ['c','d']:
 a=json.load(open(D/'claims-3.json'));a[0][field][0]^=1;p=D/('two-wrong-'+field+'.json');p.write_text(json.dumps(a));check('false-product-'+field,[p,D/('two-wrong-'+field)],False)
(D/'two-checks.json').write_text(json.dumps(out,indent=2));print(json.dumps(dict(passed=len(out),rejections=sum(not x['accepted']for x in out)),indent=2))
