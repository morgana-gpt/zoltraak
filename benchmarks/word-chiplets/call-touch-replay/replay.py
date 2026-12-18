#!/usr/bin/env python3
"""Rebuild and validate the ordinary existing-empty CALL touch fragment."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import subprocess

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
BASE=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets')
RUNTIME=BASE/'keccak-be-integration-v1'/'runtime'
ROOT_JOIN='b24ae9997ffd87226417253ed0c442f132b6e37a'

def run(arguments,**kwargs):
    print('+',' '.join(map(str,arguments)),flush=True)
    subprocess.run(list(map(str,arguments)),check=True,**kwargs)

def imports(content):return re.findall(r'^import (ZkEvm[.\w]*)$',content,re.M)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work-dir',type=Path,required=True)
    parser.add_argument('--source-commit',default='d9868b6d22e85d1575a16567516f889ac613995e')
    parser.add_argument('--prepared-call-replay',type=Path,default=BASE/'call-replay-from-git')
    parser.add_argument('--prepare-from-git',action='store_true')
    parser.add_argument('--generate-only',action='store_true')
    parser.add_argument('--lean',type=Path,default=Path.home()/'.elan/toolchains/leanprover--lean4---v4.36.0/bin/lean')
    args=parser.parse_args()
    metadata=HERE/'frozen-gate.json'
    recorded=json.loads(metadata.read_text()) if metadata.exists() else None
    if recorded:
        for name,digest in recorded['source_files'].items():
            if hashlib.sha256((HERE/name).read_bytes()).hexdigest()!=digest:raise SystemExit(f'Touch replay source hash mismatch: {name}')
    resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
    work=args.work_dir.resolve()
    if work==REPO or REPO in work.parents:raise SystemExit('Use an artifact directory outside the checkout')
    work.mkdir(parents=True,exist_ok=True);source_root=work/'source';olean=work/'olean';source_root.mkdir(exist_ok=True);olean.mkdir(exist_ok=True)
    env=dict(os.environ,LEAN_PATH=str(olean),RAYON_NUM_THREADS='4')
    if args.prepare_from_git:run(['python3',HERE.parent/'call-replay'/'replay.py','--work-dir',args.prepared_call_replay,'--prepare-only'])
    old=args.prepared_call_replay/'.local'/'call-empty-fixtures.json'
    old_meta=json.loads((HERE.parent/'call-replay'/'frozen-gate.json').read_text())
    if hashlib.sha256(old.read_bytes()).hexdigest()!=old_meta['fixture_files']['call-empty-fixtures.json']:raise SystemExit('Prior empty-CALL fixture hash mismatch')
    built=set();rebuilt={}
    def build(module):
        if module in built:return
        relative=Path(*module.split('.')).with_suffix('.lean')
        revision=ROOT_JOIN if module in ['ZkEvm.WordDsl.RootMessage','ZkEvm.WordDsl.RootProtocol'] else args.source_commit
        content=subprocess.check_output(['git','-C',REPO,'show',f'{revision}:ZoltraakEVM/{relative}'],text=True)
        target=source_root/relative;target.parent.mkdir(parents=True,exist_ok=True);unchanged=target.exists() and target.read_text()==content
        if not unchanged:target.write_text(content)
        dependencies=imports(content)
        for dependency in dependencies:build(dependency)
        output=olean/relative.with_suffix('.olean');output.parent.mkdir(parents=True,exist_ok=True)
        rebuilt[module]=not unchanged or not output.exists() or any(rebuilt[d] for d in dependencies)
        if rebuilt[module]:run([args.lean,'-o',output,relative],cwd=source_root,env=env)
        built.add(module)
    exporter=HERE/'export-call-touch.lean'
    for module in imports(exporter.read_text()):build(module)
    sources=work/'touch-sources.json';fixtures=work/'touch-fixtures.json';report=work/'touch-proof-report.json'
    run([args.lean,'--run',exporter,sources],cwd=source_root,env=env)
    run(['python3',HERE/'make-fixtures.py',old,sources,fixtures])
    if recorded:
        for path,key in [(sources,'export_sha256'),(fixtures,'fixtures_sha256')]:
            if hashlib.sha256(path.read_bytes()).hexdigest()!=recorded[key]:raise SystemExit(f'Touch export/fixture hash mismatch: {path}')
    runtime=RUNTIME/'librcs-3faf0d42e8ceb841.rlib'
    if hashlib.sha256(runtime.read_bytes()).hexdigest()!='d6152636142ec71eb94579d9dd224f8a94907af929ac62ae79465f0e017cd2f2':raise SystemExit('Frozen runtime hash mismatch')
    driver=work/'check-call-touch'
    run(['rustc','--edition=2024','-O',HERE/'check-call-touch.rs','--extern',f'rcs={runtime}','--extern',f'serde_json={RUNTIME}/libserde_json-b82b5f58e6e842d8.rlib','--extern',f'parallel={RUNTIME}/libexperimental_parallel-33bb48ff5bbc9159.rlib','-L',f'dependency={RUNTIME}','-o',driver])
    command=[driver,sources,fixtures,report]
    if args.generate_only:command.append('--generate-only')
    run(command,cwd=work,env=env)
    if recorded and not args.generate_only:
        if json.loads(report.read_text())!=recorded['report']:raise SystemExit('Touch proof report differs from the recorded gate')
        print('Exact touch gate reproduced: five complete proofs, eight false proofs and 110 guards.',flush=True)

if __name__=='__main__':main()
