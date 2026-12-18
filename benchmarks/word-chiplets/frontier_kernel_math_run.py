#!/usr/bin/env python3
"""Extract the actual first-bind source and compare with dense mathematical weights."""
import hashlib,json,os,resource,subprocess,sys
from pathlib import Path
root=Path(__file__).resolve().parents[2];original_path=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=False)
original=json.loads(original_path.read_text());libraries={r['target']:Path(r['frozen']) for r in original['libraries']}
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
for r in original['libraries']:assert sha(Path(r['frozen']))==r['sha256']
text=(root/'src/word_chiplets/packed_frontier.rs').read_text()
def item(start):
    begin=text.index(start);brace=text.index('{',begin);end=brace+1;depth=1
    while depth:depth+=(text[end]=='{')-(text[end]=='}');end+=1
    return text[begin:end]
head='''use rcs::word_chiplets::{bit_bridge::WordFunctional,factored::ImageTerm};
use super::staged_prefix::Pair;
use rcs::{E,Error,ErrorPath,ErrorType,Result};
use primitives::field::{F64,F128};
use std::{collections::{BTreeMap,BTreeSet},sync::Arc};
fn invalid(s: &'static str)->Error {Error::new(ErrorPath::Statement,ErrorType::MustNotHappen,s)}
'''
functions='\n'.join(item('fn '+name+'(') for name in ['native','scalar','point','suffix','key','eq','apply'])
core=text[text.index('struct NibbleMap'):text.index('pub(super) struct PackedFrontierPort')]
# The prefix includes all actual cache/bind support, no private packed kernels.
port=item('pub(super) struct PackedFrontierPort')+'\n'+item("impl<'a> PackedFrontierPort")
first=item('    pub fn first_coefficients(');port=port.replace(first,'')
source=out/'actual.rs';source.write_text(head+functions+'\n'+core+'\n'+port)
command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native','--cfg','feature="prover"',str(root/'benchmarks/word-chiplets/frontier_kernel_math.rs')]
for alias,target in [('rcs','rcs'),('primitives','experimental_primitives'),('parallel','experimental_parallel'),('serde_json','serde_json'),('tracing','tracing')]:command+=['--extern',f'{alias}={libraries[target]}']
command+=['-L',f'dependency={libraries["rcs"].parent}','-o',str(out/'check')]
env=os.environ.copy();env.update(FRONTIER_KERNEL_SOURCE=str(source),RAYON_NUM_THREADS='4')
build=subprocess.run(command,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'build.log').write_text(build.stdout)
assert build.returncode==0,build.stdout
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
run=subprocess.run([str(out/'check')],env=env,preexec_fn=cap,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'run.log').write_text(run.stdout)
manifest={'scope':__doc__,'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),
    'source_sha256':sha(root/'src/word_chiplets/packed_frontier.rs'),'extracted_sha256':sha(source),'runtime_manifest_sha256':sha(original_path),
    'compile':command,'returncode':run.returncode};(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
assert run.returncode==0,run.stdout
print(run.stdout,end='')
