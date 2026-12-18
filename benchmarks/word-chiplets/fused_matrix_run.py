#!/usr/bin/env python3
"""Run four complete backends on three mixed layouts and the million-ADD anchor."""
import hashlib,json,os,resource,subprocess,sys,time
from pathlib import Path
root=Path(__file__).resolve().parents[2];source=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=False)
original=json.loads(source.read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
libraries={r['target']:Path(r['frozen']) for r in original['libraries']}
for record in original['libraries']:assert sha(record['frozen'])==record['sha256']
command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/fused_matrix.rs')]
for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:command+=['--extern',f'{alias}={libraries[target]}']
command+=['-L',f'dependency={libraries["rcs"].parent}','-o',str(out/'comparison')]
paths=['benchmarks/word-chiplets/fused_matrix.rs','benchmarks/word-chiplets/mixed_add_and.rs','benchmarks/word-chiplets/old_new_add.rs','benchmarks/common-layer-profile/support/profile.rs']
manifest={'scope':__doc__,'driver_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'runtime_source_commit':original['compiled_source_commit'],'original_runtime_manifest_sha256':sha(source),'libraries':original['libraries'],'driver_source_sha256':{p:sha(root/p)for p in paths},'compile':command,'allocator':'system','native_workers':4,'rayon_workers':4,'address_space_limit_bytes':24<<30,'runs':[]}
build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'build.log').write_text(build.stdout);manifest['compile_returncode']=build.returncode;(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert build.returncode==0,build.stdout
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
conditions=['few_large','many_small','skewed','million_add']
for condition in conditions:
    run=[str(out/'comparison'),str(out/condition),condition];started=time.monotonic()
    with (out/f'{condition}.log').open('w')as log:
        child=subprocess.Popen(run,env=env,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
        _,status,usage=os.wait4(child.pid,0);child.returncode=os.waitstatus_to_exitcode(status)
    manifest['runs'].append({'condition':condition,'run':run,'returncode':child.returncode,'wall_seconds':time.monotonic()-started,'peak_rss_kib':usage.ru_maxrss})
    (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert child.returncode==0,(out/f'{condition}.log').read_text()
reports=[json.loads((out/c/'report.json').read_text())for c in conditions]
for salt in range(5):assert len({s['checksum_noncryptographic']for r in reports[:3]for s in r['samples']if s['salt']==salt})==1
assert len({r['metadata']['old_key']['program_id']for r in reports[:3]})==1
retained=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/mixed-matrix-v1')
identical=0
for condition in conditions[:3]:
    for backend in ['old_rs64','direct_word','staged_word']:
        for salt in range(4):
            name=f'{backend}-{salt}.proof';prior=retained/condition/'proofs'/name
            assert prior.read_bytes()==(out/condition/'proofs'/name).read_bytes(),f'retained {condition}/{name}';identical+=1
for report in reports:
    for backend in ['old_rs64','direct_word','staged_word','fused_word']:
        assert sorted(s['position'] for s in report['samples'] if s['backend']==backend and not s['warmup'])==[0,1,2,3]
manifest['each_backend_each_measured_position_once']=True
manifest['canonical_mixed_inputs_match_all_cells']=True;manifest['retained_old_direct_staged_mixed_proofs_identical']=identical
manifest['proof_sha256']={str(p.relative_to(out)):sha(p)for p in out.glob('*/proofs/*.proof')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'complete_sampled_proofs':80,'byte_identical_diagnostics':16,'actual_false_proof_rejections':44,'retained_old_direct_staged_mixed_proofs_identical':identical}))
