#!/usr/bin/env python3
"""One retained-stream homogeneous reference/profile diagnostic per runtime."""
import hashlib,json,os,resource,subprocess,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2]
reference_path,cargo_path,out=map(Path,sys.argv[1:4]);out=out.resolve();out.mkdir(parents=True,exist_ok=False)
reference=json.loads(reference_path.read_text());artifacts=[json.loads(line)for line in cargo_path.read_text().splitlines()]
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
for r in reference['libraries']:assert sha(r['frozen'])==r['sha256']
known={r['sha256']:r['frozen']for r in reference['libraries']}
candidate=[];runtime=out/'runtime';runtime.mkdir()
for a in artifacts:
 if a.get('reason')!='compiler-artifact':continue
 for filename in a['filenames']:
  p=Path(filename)
  if p.suffix not in ['.rlib','.so']:continue
  digest=sha(p)
  import shutil
  dest=runtime/p.name
  if not dest.exists():
   if digest in known:
    try:os.link(known[digest],dest)
    except OSError:shutil.copy2(known[digest],dest)
   else:shutil.copy2(p,dest)
  assert sha(dest)==digest;frozen=str(dest)
  candidate.append({'target':a['target']['name'],'package_id':a['package_id'],'frozen':frozen,'sha256':digest})
retained=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-transport-v1/comparison/million_add/proofs/fused_word-1.proof')
manifest={'scope':__doc__,'reference_source_commit':reference['compiled_source_commit'],'driver_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'retained_proof_sha256':sha(retained),'runs':[]}
# Exact build source is a recorded input, not inferred from a later documentation commit.
manifest['candidate_build_source_commit']=subprocess.check_output(['git','rev-parse',sys.argv[4] if len(sys.argv)>4 else '478dac6'],cwd=root,text=True).strip()
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
for mode,records in [('reference',reference['libraries']),('profile',candidate)]:
 run_out=out/mode;run_out.mkdir()
 libs={r['target']:r['frozen']for r in records}
 cmd=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/fused_coefficient_profile.rs')]
 for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:cmd+=['--extern',f'{alias}={libs[target]}']
 # Candidate dependencies may be reused verbatim from the reference snapshot.
 for directory in sorted({str(Path(r['frozen']).parent)for r in records}):cmd+=['-L',f'dependency={directory}']
 cmd+=['-o',str(run_out/'check')]
 built=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(run_out/'build.log').write_text(built.stdout);assert built.returncode==0,built.stdout
 execute=[str(run_out/'check'),str(run_out/'result'),str(retained)]
 with (run_out/'run.log').open('w')as log:
  child=subprocess.Popen(execute,env=env,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
  _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
 manifest['runs'].append({'mode':mode,'libraries':records,'compile':cmd,'run':execute,'returncode':child.returncode,'peak_rss_kib':usage.ru_maxrss,'executable_sha256':sha(run_out/'check')})
 (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert child.returncode==0,(run_out/'run.log').read_text()
proofs=[out/mode/'result/salt1.proof'for mode in ['reference','profile']];assert proofs[0].read_bytes()==proofs[1].read_bytes()==retained.read_bytes()
assert (out/'reference/result/wrong-sum.proof').read_bytes()==(out/'profile/result/wrong-sum.proof').read_bytes()
manifest['false_reference_profile_stream_identical']=True
manifest['retained_reference_profile_stream_identical']=True
manifest['proof_sha256']={str(p.relative_to(out)):sha(p)for p in out.glob('*/result/*.proof')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'complete_proofs_per_runtime':3,'retained_stream_byte_identical':True,'false_sum_and_trailing_rejections_per_runtime':2}))
