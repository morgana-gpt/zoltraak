#!/usr/bin/env python3
"""Run complete new keyed fused-mode controls against frozen actual libraries."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('frozen_full',type=Path)
parser.add_argument('out',type=Path)
args=parser.parse_args()
root=Path(__file__).resolve().parents[2]
out=args.out.resolve();out.mkdir(exist_ok=False)
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
original=json.loads((args.frozen_full/'manifest.json').read_text())
records=next(run['libraries'] for run in original['runs'] if run['mode']=='candidate')
for record in records:assert sha(record['frozen'])==record['sha256']
libs={record['target']:record['frozen'] for record in records}
cmd=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native','--cfg','packed_first_api',str(root/'benchmarks/word-chiplets/fused_transport_check.rs')]
for alias,target in [('rcs','rcs'),('primitives','experimental_primitives'),('parallel','experimental_parallel'),('serde_json','serde_json'),('rayon','rayon'),('leanvm_verifier','verifier'),('tracing','tracing')]:cmd+=['--extern',f'{alias}={libs[target]}']
cmd+=['-L',f'dependency={Path(libs["rcs"]).parent}','-o',str(out/'check')]
p=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
(out/'build.log').write_text(p.stdout);assert p.returncode==0,p.stdout
run=[str(out/'check'),str(out/'result')]
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
with (out/'run.log').open('w')as log:
    child=subprocess.Popen(run,stdout=log,stderr=subprocess.STDOUT,env=env,preexec_fn=cap)
    _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
manifest={'scope':'complete fused keyed-mode acceptance and rejection controls; no benchmark','source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'reference_manifest_sha256':sha(args.frozen_full/'manifest.json'),'libraries':records,'compile':cmd,'run':run,'returncode':child.returncode,'peak_rss_kib':usage.ru_maxrss,'executable_sha256':sha(out/'check'),'finished_utc':datetime.datetime.now(datetime.timezone.utc).isoformat()}
manifest['proof_sha256']={p.name:sha(p)for p in sorted((out/'result').glob('*.proof'))}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
assert child.returncode==0,(out/'run.log').read_text()
print((out/'run.log').read_text())
