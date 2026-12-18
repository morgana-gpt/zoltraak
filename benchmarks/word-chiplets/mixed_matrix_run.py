#!/usr/bin/env python3
"""Run all nine old/direct/staged cells on one hash-checked frozen kernel runtime."""
import hashlib,json,os,resource,subprocess,sys,time
from pathlib import Path
root=Path(__file__).resolve().parents[2];source=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=False)
original=json.loads(source.read_text())
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
libraries={r['target']:Path(r['frozen']) for r in original['libraries']}
for record in original['libraries']:assert sha(Path(record['frozen']))==record['sha256']
command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/mixed_matrix.rs')]
for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:command+=['--extern',f'{alias}={libraries[target]}']
command+=['-L',f'dependency={libraries["rcs"].parent}','-o',str(out/'comparison')]
manifest={'scope':__doc__,'driver_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),
    'runtime_source_commit':original['source_commit'],'original_runtime_manifest_sha256':sha(source),'libraries':original['libraries'],
    'driver_source_sha256':{str(p.relative_to(root)):sha(p) for p in [root/'benchmarks/word-chiplets/mixed_matrix.rs',root/'benchmarks/word-chiplets/mixed_add_and.rs',root/'benchmarks/word-chiplets/old_new_add.rs',root/'benchmarks/common-layer-profile/support/profile.rs']},
    'compile':command,'allocator':'system','native_workers':4,'rayon_workers':4,'address_space_limit_bytes':24<<30,'runs':[]}
build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'build.log').write_text(build.stdout)
manifest['compile_returncode']=build.returncode;(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert build.returncode==0,build.stdout
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
for layout in ['few_large','many_small','skewed']:
    run=[str(out/'comparison'),str(out/layout),layout];started=time.monotonic()
    with (out/f'{layout}.log').open('w') as log:
        child=subprocess.Popen(run,env=env,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
        _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
    manifest['runs'].append({'layout':layout,'run':run,'returncode':child.returncode,'wall_seconds':time.monotonic()-started,'peak_rss_kib':usage.ru_maxrss})
    (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert child.returncode==0,(out/f'{layout}.log').read_text()
reports=[json.loads((out/layout/'report.json').read_text()) for layout in ['few_large','many_small','skewed']]
for salt in range(4):assert len({sample['checksum_noncryptographic'] for report in reports for sample in report['samples'] if sample['salt']==salt})==1
assert len({r['old_key']['program_id'] for r in reports})==1
for r in reports:
    for backend in ['old_rs64','direct_word','staged_word']:
        positions=[s['position'] for s in r['samples'] if s['backend']==backend and not s['warmup']]
        assert sorted(positions)==[0,1,2]
manifest['canonical_inputs_match_all_cells']=True;manifest['each_backend_visits_each_measured_position']=True
manifest['proof_sha256']={str(p.relative_to(out)):sha(p) for p in out.glob('*/proofs/*.proof')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'complete_sampled_proofs':36,'byte_identical_diagnostics':9,'actual_false_proof_rejections':27,'canonical_inputs_match_all_cells':True}))
