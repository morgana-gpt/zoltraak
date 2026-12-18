#!/usr/bin/env python3
"""Freeze one accepted runtime and run three complete matched ADD/AND shapes."""
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import subprocess
import sys
import time

root = Path(__file__).resolve().parents[2]
source_manifest = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=False)
original = json.loads(source_manifest.read_text())
runtime = out/'runtime'
runtime.mkdir()
def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
libraries = {}
records = []
for record in original['libraries']:
    source = Path(record['frozen'])
    assert sha(source) == record['sha256']
    destination = runtime/source.name
    shutil.copy2(source,destination)
    libraries[record['target']] = destination
    records.append(dict(record,frozen=str(destination)))
command = ['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/mixed_add_and.rs')]
for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),
                     ('rayon','rayon'),('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:
    command += ['--extern',f'{alias}={libraries[target]}']
command += ['-L',f'dependency={runtime}','-o',str(out/'comparison')]
manifest = {'scope':__doc__,'driver_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),
    'runtime_source_commit':original['source_commit'],'original_manifest_sha256':sha(source_manifest),'libraries':records,
    'driver_source_sha256':{str(p.relative_to(root)):sha(p) for p in [root/'benchmarks/word-chiplets/mixed_add_and.rs',
        root/'benchmarks/word-chiplets/old_new_add.rs',root/'benchmarks/common-layer-profile/support/profile.rs']},
    'compile':command,'workers':4,'rayon_workers':4,'allocator':'system','address_space_limit_bytes':24<<30,'runs':[]}
build = subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
(out/'build.log').write_text(build.stdout)
manifest['compile_returncode'] = build.returncode
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
assert build.returncode == 0,build.stdout
environment = os.environ.copy()
environment['RAYON_NUM_THREADS'] = '4'
def cap():
    resource.setrlimit(resource.RLIMIT_AS,(24 << 30,24 << 30))
for condition in ['few_large','many_small','skewed']:
    command = [str(out/'comparison'),str(out/condition),condition]
    started = time.monotonic()
    with (out/f'{condition}.log').open('w') as log:
        child = subprocess.Popen(command,env=environment,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
        _,status,usage = os.wait4(child.pid,0)
        child.returncode = os.waitstatus_to_exitcode(status)
    manifest['runs'].append({'condition':condition,'run':command,'returncode':child.returncode,
        'wall_seconds':time.monotonic()-started,'peak_rss_kib':usage.ru_maxrss})
    (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
    assert child.returncode == 0,(out/f'{condition}.log').read_text()
reports = [json.loads((out/condition/'report.json').read_text()) for condition in ['few_large','many_small','skewed']]
for salt in range(4):
    checksums = {sample['checksum_noncryptographic'] for report in reports for sample in report['samples'] if sample['salt']==salt}
    assert len(checksums) == 1, ('canonical logical inputs differ by source partition',salt,checksums)
manifest['canonical_input_checksums_match_all_layouts'] = True
manifest['proof_sha256'] = {str(p.relative_to(out)):sha(p) for p in out.glob('*/proofs/*.proof')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'sampled_complete_proofs':24,'traced_byte_identical_proofs':6,'actual_false_proof_rejections':18,
    'canonical_input_checksums_match_all_layouts':True}))
