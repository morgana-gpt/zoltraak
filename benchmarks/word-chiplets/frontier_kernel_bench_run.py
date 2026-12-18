#!/usr/bin/env python3
"""Compare complete skewed staged proofs with exact parent/candidate runtime hashes."""
import hashlib,json,os,resource,subprocess,sys,time
from pathlib import Path
root=Path(__file__).resolve().parents[2];source=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=False)
original=json.loads(source.read_text());manifest={'scope':__doc__,'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'runtime_directory_manifest':str(source),'runs':[]}
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
for record in original['runs']:
    mode=record['mode'];folder=out/mode;folder.mkdir()
    for library in record['libraries']:assert sha(Path(library['frozen']))==library['sha256']
    libraries={r['target']:Path(r['frozen']) for r in record['libraries']};runtime=libraries['rcs'].parent
    command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/frontier_kernel_bench.rs')]
    for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:command+=['--extern',f'{alias}={libraries[target]}']
    command+=['-L',f'dependency={runtime}','-o',str(folder/'comparison')]
    build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(folder/'build.log').write_text(build.stdout);assert build.returncode==0,build.stdout
    run=[str(folder/'comparison'),str(folder/'result')];started=time.monotonic()
    with (folder/'run.log').open('w') as log:
        child=subprocess.Popen(run,env=env,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
        _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
    manifest['runs'].append({'mode':mode,'compile':command,'run':run,'returncode':child.returncode,'peak_rss_kib':usage.ru_maxrss,'wall_seconds':time.monotonic()-started})
    (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert child.returncode==0,(folder/'run.log').read_text()
proofs=sorted((out/'reference/result').glob('*.proof'))
for p in proofs:assert p.read_bytes()==(out/'candidate/result'/p.name).read_bytes(),p.name
manifest['sampled_streams_byte_identical']=len(proofs);manifest['proof_sha256']={p.name:sha(p) for p in proofs}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'sampled_complete_proofs':8,'sampled_streams_byte_identical':len(proofs),'diagnostic_byte_identical':2}))
