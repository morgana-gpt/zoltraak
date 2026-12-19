#!/usr/bin/env python3
"""Compile isolated current RS64 fold kernels against explicit frozen dependencies."""
import argparse, hashlib, json, os, subprocess
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('runtime_manifest',type=Path);p.add_argument('fresh_output',type=Path)
a=p.parse_args();root=Path(__file__).resolve().parents[2];out=a.fresh_output.resolve();out.mkdir(parents=True,exist_ok=False)
def sha(path):return hashlib.sha256(Path(path).read_bytes()).hexdigest()
s=(root/'src/verifier/prover/rs64.rs').read_text()
def item(signature):
 i=s.index(signature);j=s.index('{',i)+1;n=1
 while n:n+=(s[j]=='{')-(s[j]=='}');j+=1
 return s[i:j]
extract=out/'extract.rs';extract.write_text('\n'.join(item(t)for t in ['pub(crate) struct Operands','impl Operands','pub(crate) fn fold(','pub(crate) fn fold_blocked(']))
m=json.loads(a.runtime_manifest.read_text());libs={r['target']:r['frozen']for r in m['libraries']}
for r in m['libraries']:assert sha(r['frozen'])==r['sha256'],r['frozen']
command=['rustc','--edition=2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/component-packing/fold_audit.rs'),'-L','dependency='+str(Path(libs['rcs']).parent)]
for alias,target in [('primitives','experimental_primitives'),('parallel','experimental_parallel'),('serde_json','serde_json')]:command+=['--extern',alias+'='+libs[target]]
command+=['-o',str(out/'audit')]
env={**os.environ,'COMPONENT_FOLD_SOURCE':str(extract),'RAYON_NUM_THREADS':'4'}
build=subprocess.run(command,env=env,capture_output=True,text=True);(out/'build.log').write_text(build.stdout+build.stderr);assert build.returncode==0,build.stderr
record={'scope':'Isolated exact current-source kernels; allocation included and drop excluded. Not complete-prover timing.','runtime_manifest_sha256':sha(a.runtime_manifest),'kernel_source_sha256':sha(root/'src/verifier/prover/rs64.rs'),'extract_sha256':sha(extract),'harness_sha256':sha(root/'benchmarks/component-packing/fold_audit.rs'),'compile':command,'environment':{'COMPONENT_FOLD_SOURCE':str(extract),'RAYON_NUM_THREADS':'4'}}
(out/'manifest.json').write_text(json.dumps(record,indent=2)+'\n')
with (out/'samples.jsonl').open('w')as log:subprocess.run([str(out/'audit')],env=env,stdout=log,check=True)
for line in (out/'samples.jsonl').read_text().splitlines():
 r=json.loads(line);print(r['rows'],r['words_per_row'],r['entropy'],[(v['variant'],round(v['median_ms'],3))for v in r['records']])
