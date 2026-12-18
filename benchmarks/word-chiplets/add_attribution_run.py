#!/usr/bin/env python3
"""Freeze one exact runtime and run only the warmed old/direct ADD pair."""
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import sys
import time

manifest_path=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(exist_ok=False)
original=json.loads(manifest_path.read_text());runtime=out/'runtime';runtime.mkdir()
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
libraries={};records=[]
for record in original['libraries']:
    source=Path(record['frozen']);assert sha(source)==record['sha256']
    target=runtime/source.name;shutil.copy2(source,target);libraries[record['target']]=target
    records.append(dict(record,frozen=str(target)))
command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native','benchmarks/word-chiplets/add_attribution.rs']
for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:
    command+=['--extern',f'{alias}={libraries[target]}']
command+=['-L',f'dependency={runtime}','-o',str(out/'comparison')]
build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'build.log').write_text(build.stdout)
assert build.returncode==0,build.stdout
environment=os.environ.copy();environment['RAYON_NUM_THREADS']='4'
old_anchor=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/homogeneous-profile-v1/result/proofs/old-1.proof')
direct_anchor=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/lazy-projections-comparison-v1/candidate/addition/salt1.proof')
run=[str(out/'comparison'),str(out/'result'),str(old_anchor),str(direct_anchor)]
manifest={'scope':'one exact frozen runtime, only old/direct homogeneous ADD full proofs and byte-identical trace diagnostics',
    'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'library_source_commit':original['source_commit'],
    'original_runtime_manifest_sha256':sha(manifest_path),'libraries':records,'compile':command,'run':run,
    'old_anchor_sha256':sha(old_anchor),'direct_anchor_sha256':sha(direct_anchor),'jobs':4,'rayon_workers':4,'allocator':'system','address_space_limit_bytes':24<<30}
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
started=time.monotonic()
with (out/'run.log').open('w') as log:
    child=subprocess.Popen(run,env=environment,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
    _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
manifest.update(returncode=child.returncode,wall_seconds=time.monotonic()-started,peak_rss_kib=usage.ru_maxrss)
manifest['proof_sha256']={str(p.relative_to(out)):sha(p) for p in out.glob('result/proofs/*.proof')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
assert child.returncode==0,(out/'run.log').read_text()
print(json.dumps({k:manifest[k] for k in ['returncode','wall_seconds','peak_rss_kib']}))
