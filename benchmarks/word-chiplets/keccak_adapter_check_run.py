#!/usr/bin/env python3
"""Run specialized Keccak full proofs and pre-Keccak side-17 byte controls."""
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys

base=Path(sys.argv[1]).resolve();original=json.loads((base/'manifest.json').read_text())
out=base/'keccak';out.mkdir(exist_ok=False)
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
records=[]
for name,mode,source in [('specialized','candidate','keccak_adapter_check.rs'),
                         ('side17-reference','reference','keccak_side17_compat.rs'),
                         ('side17-candidate','candidate','keccak_side17_compat.rs')]:
    runtime=next(r for r in original['runs'] if r['mode']==mode)
    for r in runtime['libraries']:
        assert hashlib.sha256(Path(r['frozen']).read_bytes()).hexdigest()==r['sha256']
    libraries={r['target']:r['frozen'] for r in runtime['libraries']}
    command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',
             'benchmarks/word-chiplets/'+source]
    for alias,target in [('rcs','rcs'),('primitives','experimental_primitives'),('parallel','experimental_parallel'),
                          ('serde_json','serde_json'),('rayon','rayon'),('leanvm_verifier','verifier'),('tracing','tracing')]:
        command+=['--extern',f'{alias}={libraries[target]}']
    command+=['-L',f'dependency={Path(libraries["rcs"]).parent}','-o',str(out/name)]
    build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    (out/f'{name}-build.log').write_text(build.stdout);assert build.returncode==0,build.stdout
    run=[str(out/name),str(out/f'{name}-result')]
    with (out/f'{name}-run.log').open('w') as log:
        child=subprocess.Popen(run,stdout=log,stderr=subprocess.STDOUT,env=env,preexec_fn=cap)
        _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
    records.append({'name':name,'runtime':mode,'compile':command,'run':run,'returncode':child.returncode,'peak_rss_kib':usage.ru_maxrss})
    (out/'manifest.json').write_text(json.dumps({'scope':'specialized Keccak full authentication; side-id-17 old-program exact compatibility','source_commit':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'runs':records},indent=2)+'\n')
    assert child.returncode==0,(out/f'{name}-run.log').read_text()
    report=json.loads((out/f'{name}-result/report.json').read_text())
    print(json.dumps({k:v for k,v in report.items() if k!='records'}),flush=True)
reference=out/'side17-reference-result';candidate=out/'side17-candidate-result'
proofs=sorted(reference.glob('*.proof'))
for path in proofs:assert path.read_bytes()==(candidate/path.name).read_bytes(),path.name
manifest=json.loads((out/'manifest.json').read_text());manifest['paired_side17_streams_byte_identical']=len(proofs)
manifest['proof_sha256']={str(p.relative_to(out)):hashlib.sha256(p.read_bytes()).hexdigest() for p in out.glob('*-result/*.proof')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'side17_byte_identical':len(proofs)}))
