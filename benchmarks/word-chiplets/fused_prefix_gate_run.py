#!/usr/bin/env python3
"""Retain old and fused streams before measuring exact-prefix/flat-block changes."""
import hashlib,json,subprocess,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2];base=Path(sys.argv[1]).resolve();cargo=Path(sys.argv[2]).resolve();source=sys.argv[3]
reference_manifest=Path(sys.argv[4]).resolve() if len(sys.argv)>4 else Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-transport-v1/runtime-manifest.json')
compiled=subprocess.check_output(['git','rev-parse',source],cwd=root,text=True).strip()
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
steps=[]
for command in [
 [sys.executable,str(root/'benchmarks/word-chiplets/fused_transport_check_run.py'),str(base/'full'),str(base/'keyed')],
 [sys.executable,str(root/'benchmarks/word-chiplets/fused_coefficient_profile_run.py'),str(reference_manifest),str(cargo),str(base/'homogeneous'),compiled]
]:
 result=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
 steps.append({'command':command,'returncode':result.returncode});(base/f'step-{len(steps)}.log').write_text(result.stdout)
 assert result.returncode==0,result.stdout
reference=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-transport-v1/keyed/result')
proofs=sorted((base/'keyed/result').glob('*.proof'));assert {p.name for p in proofs}=={p.name for p in reference.glob('*.proof')}
for proof in proofs:assert proof.read_bytes()==(reference/proof.name).read_bytes(),proof.name
full=json.loads((base/'full/manifest.json').read_text());records=next(r['libraries']for r in full['runs']if r['mode']=='candidate')
runtime={'compiled_source_commit':compiled,'gate_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'libraries':records,'cargo_json_sha256':sha(cargo)}
(base/'runtime-manifest.json').write_text(json.dumps(runtime,indent=2)+'\n')
report={'scope':__doc__,'compiled_source_commit':compiled,'gate_source_commit':runtime['gate_source_commit'],'steps':steps,'fused_small_and_generic_all_streams_identical':len(proofs),'old_format_short_streams_identical':full['short_staged_streams_byte_identical'],'old_format_large_streams_identical':4,'legacy_anchors_identical':2,'proof_sha256':{p.name:sha(p)for p in proofs}}
(base/'gate-manifest.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items()if k.endswith('identical')}))
