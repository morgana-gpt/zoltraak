#!/usr/bin/env python3
"""Extract actual fold sources for bounded output-equivalence checks; no timing claim."""
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
manifest_path = Path(sys.argv[1]).resolve()
out = Path(sys.argv[2]).resolve()
out.mkdir(parents=True,exist_ok=False)
manifest = json.loads(manifest_path.read_text())
libraries = {r['target']:Path(r['frozen']) for r in manifest['libraries']}
def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
for r in manifest['libraries']:
    assert sha(Path(r['frozen'])) == r['sha256']
path = 'src/verifier/prover/rs64.rs'
reference_revision = '20711ceeb761e380ea07705faf48cbaf6868541f'
reference = subprocess.check_output(['git','show',f'{reference_revision}:{path}'],cwd=root,text=True)
candidate = (root/path).read_text()
def function(text,name):
    begin = text.index('pub(crate) fn '+name+'(')
    start = text.index('{',begin)
    depth = 1
    end = start + 1
    while depth:
        depth += (text[end] == '{') - (text[end] == '}')
        end += 1
    return text[begin:end]
operands = reference[reference.index('pub(crate) struct Operands'):reference.index('/// The pack weights:')]
functions = [function(reference,'fold'),function(reference,'fold_flat').replace('fn fold_flat(', 'fn fold_flat_record(',1),function(candidate,'fold_flat')]
extracted = 'use primitives::field::F128;\nconst LOW:usize=6;\n'+operands+'\n'+'\n\n'.join(functions)+'\n'
source = out/'extracted.rs'
source.write_text(extracted)
command = ['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/fold_grain.rs')]
for alias,target in [('primitives','experimental_primitives'),('parallel','experimental_parallel'),('serde_json','serde_json'),('rayon','rayon')]:
    command += ['--extern',f'{alias}={libraries[target]}']
command += ['-L',f'dependency={libraries["rcs"].parent}','-o',str(out/'check')]
environment = os.environ.copy()
environment.update(FOLD_CHECK_SOURCE=str(source),RAYON_NUM_THREADS='4')
build = subprocess.run(command,env=environment,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
(out/'build.log').write_text(build.stdout)
assert build.returncode == 0,build.stdout
def cap():
    resource.setrlimit(resource.RLIMIT_AS,(24 << 30,24 << 30))
run = subprocess.run([str(out/'check')],env=environment,preexec_fn=cap,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True)
(out/'run.log').write_text(run.stdout)
report = {'scope':__doc__,'reference_revision':reference_revision,
    'candidate_revision':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),
    'original_manifest_sha256':sha(manifest_path),'source_sha256':sha(root/path),
    'extracted_sha256':sha(source),'compile':command,'returncode':run.returncode}
(out/'manifest.json').write_text(json.dumps(report,indent=2)+'\n')
assert run.returncode == 0,run.stdout
print(run.stdout,end='')
