#!/usr/bin/env python3
"""Retain complete skewed proof bytes while profiling frontier subphases."""
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import sys
import time
root=Path(__file__).resolve().parents[2]
source_manifest=Path(sys.argv[1]).resolve()
anchor=Path(sys.argv[2]).resolve()
direct_anchor=Path(sys.argv[3]).resolve()
out=Path(sys.argv[4]).resolve();out.mkdir(parents=True,exist_ok=False)
original=json.loads(source_manifest.read_text());runtime=out/'runtime';runtime.mkdir()
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
libraries={};records=[]
for record in original['libraries']:
    source=Path(record['frozen']);assert sha(source)==record['sha256']
    destination=runtime/source.name;shutil.copy2(source,destination);libraries[record['target']]=destination
    records.append(dict(record,frozen=str(destination)))
command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/frontier_profile.rs')]
for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),
    ('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:
    command+=['--extern',f'{alias}={libraries[target]}']
command+=['-L',f'dependency={runtime}','-o',str(out/'comparison')]
manifest={'scope':__doc__,'driver_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),
    'runtime_source_commit':original['source_commit'],'original_manifest_sha256':sha(source_manifest),'staged_anchor_sha256':sha(anchor),'direct_anchor_sha256':sha(direct_anchor),
    'libraries':records,'compile':command,'workers':4,'rayon_workers':4,'allocator':'system','address_space_limit_bytes':24<<30}
build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'build.log').write_text(build.stdout)
manifest['compile_returncode']=build.returncode;(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
assert build.returncode==0,build.stdout
environment=os.environ.copy();environment['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
run=[str(out/'comparison'),str(out/'result'),str(anchor),str(direct_anchor)];started=time.monotonic()
with (out/'run.log').open('w') as log:
    child=subprocess.Popen(run,env=environment,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
    _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
manifest.update(run=run,returncode=child.returncode,wall_seconds=time.monotonic()-started,peak_rss_kib=usage.ru_maxrss)
manifest['proof_sha256']={str(p.relative_to(out)):sha(p) for p in out.glob('result/proofs/*.proof')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
assert child.returncode==0,(out/'run.log').read_text()
print(json.dumps({k:manifest[k] for k in ['returncode','wall_seconds','peak_rss_kib']}))
