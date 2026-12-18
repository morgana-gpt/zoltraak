#!/usr/bin/env python3
"""Compose published loader/property/CALL fixtures with the actual BE hash protocol."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess

HERE=Path(__file__).resolve().parent
BASE=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets')
RUNTIME=BASE/'keccak-be-integration-v1'/'runtime'

def run(arguments,**kwargs):
    print('+',' '.join(map(str,arguments)),flush=True)
    subprocess.run(list(map(str,arguments)),check=True,**kwargs)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work-dir',type=Path,required=True)
    parser.add_argument('--prepared-call-replay',type=Path,default=BASE/'call-replay-from-git')
    parser.add_argument('--prepared-sha3-replay',type=Path,default=BASE/'sha3-be-v1')
    parser.add_argument('--prepare-from-git',action='store_true')
    parser.add_argument('--generate-only',action='store_true')
    args=parser.parse_args()
    resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
    if args.prepare_from_git:
        run(['python3',HERE.parent/'call-replay'/'replay.py','--work-dir',args.prepared_call_replay,'--prepare-only'])
        run(['python3',HERE/'replay.py','--work-dir',args.prepared_sha3_replay,'--generate-only'])
    old=args.prepared_call_replay/'.local'
    gate=json.loads((HERE.parent/'call-replay'/'frozen-gate.json').read_text())
    for name,expected in [('word-dsl-v2-call-hop.json',gate['exports']['word-dsl-v2-call-hop.json']),('call-hop-fixtures.json',gate['fixture_files']['call-hop-fixtures.json'])]:
        if hashlib.sha256((old/name).read_bytes()).hexdigest()!=expected:raise SystemExit(f'Pinned one-hop export/fixture hash mismatch: {name}')
    current=args.prepared_sha3_replay/'sha3-sources.json'
    sha3_gate=json.loads((HERE/'frozen-gate.json').read_text())
    if hashlib.sha256(current.read_bytes()).hexdigest()!=sha3_gate['export_sha256']:raise SystemExit('Pinned BE source export hash mismatch')
    terminals=json.loads((old/'copy-engine-terminals.json').read_text())
    actual={v['name']:hashlib.sha256(json.dumps(v,sort_keys=True,separators=(',',':')).encode()).hexdigest() for v in terminals}
    if actual!=gate['copy_terminals']:raise SystemExit('Pinned original copy terminal records mismatch')
    runtime=RUNTIME/'librcs-3faf0d42e8ceb841.rlib'
    if hashlib.sha256(runtime.read_bytes()).hexdigest()!=sha3_gate['runtime']['sha256']:raise SystemExit('Frozen BE runtime hash mismatch')
    metadata=HERE/'loader-gate.json'
    recorded=json.loads(metadata.read_text()) if metadata.exists() else None
    if recorded:
        for name,expected in recorded['source_files'].items():
            if hashlib.sha256((HERE/name).read_bytes()).hexdigest()!=expected:raise SystemExit(f'Loader replay source hash mismatch: {name}')
    for name,expected in sha3_gate['source_files'].items():
        if hashlib.sha256((HERE/name).read_bytes()).hexdigest()!=expected:raise SystemExit(f'Checked SHA3 replay source hash mismatch: {name}')
    work=args.work_dir.resolve()
    repo=HERE.parents[2]
    if work==repo or repo in work.parents:raise SystemExit('Use an artifact directory outside the checkout')
    work.mkdir(parents=True,exist_ok=True)
    fixtures=work/'loader-fixtures.json';report=work/'loader-proof-report.json';driver=work/'check-loader'
    run(['python3',HERE/'make-loader-fixtures.py',old/'call-hop-fixtures.json',fixtures])
    if recorded and hashlib.sha256(fixtures.read_bytes()).hexdigest()!=recorded['fixtures_sha256']:raise SystemExit('Connected loader fixture hash mismatch')
    run(['rustc','--edition=2024','-O',HERE/'check-loader.rs','--extern',f'rcs={runtime}','--extern',f'serde_json={RUNTIME}/libserde_json-b82b5f58e6e842d8.rlib','--extern',f'parallel={RUNTIME}/libexperimental_parallel-33bb48ff5bbc9159.rlib','-L',f'dependency={RUNTIME}','-o',driver])
    command=[driver,old/'word-dsl-v2-call-hop.json',current,old/'copy-engine-terminals.json',fixtures,report]
    if args.generate_only:command.append('--generate-only')
    run(command,env=dict(os.environ,RAYON_NUM_THREADS='4'))
    if recorded and not args.generate_only:
        if json.loads(report.read_text())!=recorded['report']:raise SystemExit('Connected loader proof report differs from the recorded gate')
        print('Exact connected loader report reproduced: three complete proofs and eighteen actual false proofs.',flush=True)

if __name__=='__main__':main()
