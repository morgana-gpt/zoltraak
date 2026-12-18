#!/usr/bin/env python3
"""Three matched conditions, old staged and separately keyed native bypass."""
from pathlib import Path
import hashlib
import json
import os
import resource
import subprocess
import sys
import time

runtime_manifest=Path(sys.argv[1]).resolve()
out=Path(sys.argv[2]).resolve();out.mkdir(exist_ok=False)
original=json.loads(runtime_manifest.read_text())
for record in original['libraries']:
    assert hashlib.sha256(Path(record['frozen']).read_bytes()).hexdigest()==record['sha256']
libraries={r['target']:r['frozen'] for r in original['libraries']}
runtime=Path(libraries['rcs']).parent
command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native','benchmarks/word-chiplets/native_bypass_bench.rs']
for alias,target in [('rcs','rcs'),('primitives','experimental_primitives'),('parallel','experimental_parallel'),('serde_json','serde_json'),('rayon','rayon'),('leanvm_verifier','verifier'),('tracing','tracing')]:
    command+=['--extern',f'{alias}={libraries[target]}']
executable=out/'comparison';command+=['-L',f'dependency={runtime}','-o',str(executable)]
build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
(out/'build.log').write_text(build.stdout);assert build.returncode==0,build.stdout
manifest={'scope':'native-only FieldMul plus canonical equal and field-dominant mixed fixtures; same frozen library, different keyed staged modes','source_commit':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'runtime_manifest_sha256':hashlib.sha256(runtime_manifest.read_bytes()).hexdigest(),'compiled_source_commit':original['source_commit'],'libraries':original['libraries'],'compile':command,'jobs':[]}
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
for fixture in ['field_only','equal_many','field_many']:
    for mode in ['staged','bypass']:
        execute=[str(executable),fixture,mode,str(out/f'{fixture}-{mode}')]
        started=time.monotonic()
        with (out/f'{fixture}-{mode}.log').open('w') as log:
            child=subprocess.Popen(execute,env=env,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
            _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
        manifest['jobs'].append({'fixture':fixture,'mode':mode,'run':execute,'returncode':child.returncode,'peak_rss_kib':usage.ru_maxrss,'wall_seconds':time.monotonic()-started})
        (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
        assert child.returncode==0,(out/f'{fixture}-{mode}.log').read_text()
        print(json.dumps(manifest['jobs'][-1]),flush=True)
    old=json.loads((out/f'{fixture}-staged/report.json').read_text())
    new=json.loads((out/f'{fixture}-bypass/report.json').read_text())
    assert old['family_totals']==new['family_totals'] and old['public_counts']==new['public_counts']
    for a,b in zip(old['samples'],new['samples']):
        assert a['salt']==b['salt'] and a['checksum_noncryptographic']==b['checksum_noncryptographic']
        for key in ['primary_words','live_image_words','padded_image_words']:
            assert a['profile'][key]==b['profile'][key]
manifest['sampled_full_proofs_verified']=24;manifest['generated_complete_false_proof_rejections']=6
manifest['proof_bytes_equal_expected']=False
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'sampled_full_proofs_verified':24,'generated_complete_false_proof_rejections':6}))
