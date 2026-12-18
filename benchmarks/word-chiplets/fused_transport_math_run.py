#!/usr/bin/env python3
"""Compare actual routed MLE/sparse sumcheck sources with dense Boolean cubes."""
import hashlib,json,os,resource,subprocess,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2];source=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=False)
original=json.loads(source.read_text());libraries={r['target']:Path(r['frozen']) for r in original['libraries']}
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
for record in original['libraries']:assert sha(Path(record['frozen']))==record['sha256']
command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native','--cfg','feature="prover"',str(root/'benchmarks/word-chiplets/fused_transport_math.rs')]
for alias,target in [('rcs','rcs'),('pcs','experimental_pcs'),('primitives','experimental_primitives'),('parallel','experimental_parallel'),('serde_json','serde_json'),('tracing','tracing')]:command+=['--extern',f'{alias}={libraries[target]}']
command+=['-L',f'dependency={libraries["rcs"].parent}','-o',str(out/'check')]
manifest={'scope':__doc__,'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),
    'runtime_manifest_sha256':sha(source),'libraries':original['libraries'],'compile':command,
    'source_sha256':{name:sha(root/name) for name in ['src/word_chiplets/fused_coefficients.rs','src/word_chiplets/fused_prefix.rs',
        'src/word_chiplets/weight_table.rs','src/kernels/sumcheck.rs','benchmarks/word-chiplets/fused_transport_math.rs']}}
build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'build.log').write_text(build.stdout)
manifest['compile_returncode']=build.returncode;(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert build.returncode==0,build.stdout
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
run=subprocess.run([str(out/'check')],env=env,preexec_fn=cap,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'run.log').write_text(run.stdout)
manifest['returncode']=run.returncode;(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert run.returncode==0,run.stdout
print(run.stdout,end='')
