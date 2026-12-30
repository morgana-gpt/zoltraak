from pathlib import Path
import json,subprocess,shutil,os
p=Path('.local/vspark-native');tool=Path('tools/evm-message-proof/target/release/mul256-proof');out=[]
def verify(label,d,expected):
 r=subprocess.run([str(tool),'verify',str(d)],capture_output=True,text=True,env=dict(os.environ,RAYON_NUM_THREADS='1'))
 assert(r.returncode==0)==expected,(label,r.stdout,r.stderr);out.append(dict(case=label,accepted=r.returncode==0,output=r.stdout.strip(),error=r.stderr.strip()))
verify('genuine-product',p/'product-3',True);verify('genuine-keccak-coexistence',p/'product-keccak',True)
src=p/'product-3';st=json.load(open(src/'statement.json'));st['public_input'][12]^=1
d=p/'changed-public-result';d.mkdir(exist_ok=True)
for f in ['program.json','header.json','proof.bin']:shutil.copyfile(src/f,d/f)
(d/'statement.json').write_text(json.dumps(st));verify('changed-public-high-result',d,False)
proof=(src/'proof.bin').read_bytes();start=proof.index(b'Mul256-2check-v1');b=2;k=8;s=4;part=16*((1<<s)+k*(2*s+k+1)+4*b+3+2*k+1)
d=p/'omitted-second-reduction';d.mkdir(exist_ok=True)
for f in ['program.json','statement.json','header.json']:shutil.copyfile(src/f,d/f)
(d/'proof.bin').write_bytes(proof[:start+16+part]+proof[start+16+2*part:]);verify('omitted-second-reduction',d,False)
(p/'verification-report.json').write_text(json.dumps(out,indent=2));print(json.dumps(out,indent=2))
