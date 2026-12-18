#!/usr/bin/env python3
"""Build direct SHA3 sources in isolation and replay their frozen-runtime gate."""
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
RUNTIME=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/keccak-be-integration-v1/runtime')

def run(arguments,**kwargs):
    print('+',' '.join(map(str,arguments)),flush=True)
    subprocess.run(list(map(str,arguments)),check=True,**kwargs)

def imports(content):
    return re.findall(r'^import (ZkEvm[.\w]*)$',content,re.M)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work-dir',type=Path,required=True)
    parser.add_argument('--source-commit',default='adebc77f397c7d9a4e83c8323ed302ab5243269c')
    parser.add_argument('--runtime-dir',type=Path,default=RUNTIME)
    parser.add_argument('--lean',type=Path,default=Path.home()/'.elan/toolchains/leanprover--lean4---v4.36.0/bin/lean')
    parser.add_argument('--generate-only',action='store_true')
    args=parser.parse_args()
    resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
    metadata=HERE/'frozen-gate.json'
    recorded=json.loads(metadata.read_text()) if metadata.exists() else None
    def check_hash(path,expected):
        actual=hashlib.sha256(Path(path).read_bytes()).hexdigest()
        if actual!=expected:raise SystemExit(f'Hash mismatch for {path}: {actual} != {expected}')
    if recorded:
        for name,digest in recorded['source_files'].items():check_hash(HERE/name,digest)
    work=args.work_dir.resolve()
    if work==REPO or REPO in work.parents: raise SystemExit('Use an artifact directory outside the checkout')
    work.mkdir(parents=True,exist_ok=True)
    source_root=work/'source';olean=work/'olean';source_root.mkdir(exist_ok=True);olean.mkdir(exist_ok=True)
    env=dict(os.environ,LEAN_PATH=str(olean),RAYON_NUM_THREADS='4',RCS_THREADS='4')
    built=set();rebuilt={}
    def build(module):
        if module in built:return
        relative=Path(*module.split('.')).with_suffix('.lean')
        content=subprocess.check_output(['git','-C',REPO,'show',f'{args.source_commit}:ZoltraakEVM/{relative.as_posix()}'],text=True)
        target=source_root/relative;target.parent.mkdir(parents=True,exist_ok=True)
        unchanged=target.exists() and target.read_text()==content
        if not unchanged:target.write_text(content)
        dependencies=imports(content)
        for dependency in dependencies:build(dependency)
        output=olean/relative.with_suffix('.olean');output.parent.mkdir(parents=True,exist_ok=True)
        rebuilt[module]=not unchanged or not output.exists() or any(rebuilt[d] for d in dependencies)
        if rebuilt[module]:run([args.lean,'-o',output,relative],cwd=source_root,env=env)
        built.add(module)
    exporter=HERE/'export-sha3.lean'
    for module in imports(exporter.read_text()):build(module)
    sources=work/'sha3-sources.json';fixtures=work/'sha3-fixtures.json';report=work/'sha3-proof-report.json'
    run([args.lean,'--run',exporter,sources],cwd=source_root,env=env)
    run(['python3',HERE/'make-fixtures.py',fixtures])
    if recorded:
        check_hash(sources,recorded['export_sha256'])
        check_hash(fixtures,recorded['fixtures_sha256'])
    runtime=args.runtime_dir/'librcs-3faf0d42e8ceb841.rlib'
    expected='d6152636142ec71eb94579d9dd224f8a94907af929ac62ae79465f0e017cd2f2'
    if hashlib.sha256(runtime.read_bytes()).hexdigest()!=expected:raise SystemExit('Frozen BE runtime hash mismatch')
    serde=args.runtime_dir/'libserde_json-b82b5f58e6e842d8.rlib'
    driver=work/'check-sha3'
    run(['rustc','--edition=2024','-O',HERE/'check-sha3.rs','--extern',f'rcs={runtime}','--extern',f'serde_json={serde}','--extern',f'parallel={args.runtime_dir}/libexperimental_parallel-33bb48ff5bbc9159.rlib','-L',f'dependency={args.runtime_dir}','-o',driver])
    command=[driver,sources,fixtures,report]
    if args.generate_only:command.append('--generate-only')
    run(command,cwd=work,env=env)
    if recorded and not args.generate_only:
        if json.loads(report.read_text())!=recorded['report']:raise SystemExit('Replay report differs from the recorded gate')
        print('Exact report reproduced: 34 connected cases, complete proof, ten actual false proofs and four guards.',flush=True)

if __name__=='__main__':main()
