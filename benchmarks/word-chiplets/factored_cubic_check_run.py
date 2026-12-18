#!/usr/bin/env python3
"""Check targeted arithmetic and Mask streams against exact frozen runtimes."""
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys

source_root = Path(__file__).resolve().parents[2]
manifest_path = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
out.mkdir(exist_ok=False)
original = json.loads(manifest_path.read_text())
anchor = Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/lazy-projections-comparison-v1/candidate/addition/salt1.proof')
def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
def cap():
    resource.setrlimit(resource.RLIMIT_AS,(24 << 30,24 << 30))
report = {'scope':'targeted complete arithmetic controls and Mask/1M Add proof-byte equality; no timing claim',
          'driver_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=source_root,text=True).strip(),
          'original_manifest_sha256':sha(manifest_path),'direct_anchor_sha256':sha(anchor),'runs':[]}
environment = os.environ.copy()
environment['RAYON_NUM_THREADS'] = '4'
for record in original['runs']:
    mode = record['mode']
    folder = out / mode
    folder.mkdir()
    libraries = {r['target']:Path(r['frozen']) for r in record['libraries']}
    for library in record['libraries']:
        assert sha(Path(library['frozen'])) == library['sha256']
    command = ['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',
               str(source_root/'benchmarks/word-chiplets/factored_cubic_check.rs')]
    for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),
                          ('primitives','experimental_primitives'),('rayon','rayon'),('serde_json','serde_json'),
                          ('leanvm_verifier','verifier')]:
        command += ['--extern',f'{alias}={libraries[target]}']
    command += ['-L',f'dependency={libraries["rcs"].parent}','-o',str(folder/'check')]
    build = subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
    (folder/'build.log').write_text(build.stdout)
    assert build.returncode == 0,build.stdout
    run = [str(folder/'check'),str(folder/'result'),str(anchor)]
    with (folder/'run.log').open('w') as log:
        child = subprocess.Popen(run,env=environment,preexec_fn=cap,stdout=log,stderr=subprocess.STDOUT)
        _,status,usage = os.wait4(child.pid,0)
        child.returncode = os.waitstatus_to_exitcode(status)
    report['runs'].append({'mode':mode,'compile':command,'run':run,
        'returncode':child.returncode,'peak_rss_kib':usage.ru_maxrss})
    (out/'manifest.json').write_text(json.dumps(report,indent=2)+'\n')
    assert child.returncode == 0,(folder/'run.log').read_text()
proofs = sorted((out/'reference/result').glob('*.proof'))
for path in proofs:
    assert path.read_bytes() == (out/'candidate/result'/path.name).read_bytes(),path.name
report['streams_byte_identical'] = len(proofs)
report['proof_sha256'] = {p.name:sha(p) for p in proofs}
(out/'manifest.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({'streams_byte_identical':len(proofs)}))
