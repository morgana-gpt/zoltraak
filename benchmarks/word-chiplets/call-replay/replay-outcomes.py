#!/usr/bin/env python3
"""Reproduce the additional warm-native/OOG gate from published Git sources."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
META=json.loads((HERE/'outcome-gate.json').read_text())
OLD_ENGINE='/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json'


def run(arguments,**kwargs):
    print('+',' '.join(str(value) for value in arguments),flush=True)
    subprocess.run([str(value) for value in arguments],check=True,**kwargs)


def require_hash(path,digest):
    actual=hashlib.sha256(Path(path).read_bytes()).hexdigest()
    if actual!=digest: raise SystemExit(f'Hash mismatch for {path}: {actual} != {digest}')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work-dir',type=Path,required=True)
    parser.add_argument('--lean',type=Path,default=Path.home()/'.elan/toolchains/leanprover--lean4---v4.36.0/bin/lean')
    parser.add_argument('--runtime',type=Path,default=Path(META['runtime']['path']))
    parser.add_argument('--deps',type=Path,default=Path('/home/codex/work/lean-agents/word-chiplets/.local/word-target/release/deps'))
    parser.add_argument('--prepare-only',action='store_true')
    args=parser.parse_args()
    work=args.work_dir.resolve()
    for name,digest in META['source_files'].items(): require_hash(HERE/name,digest)
    run([sys.executable,HERE/'replay.py','--work-dir',work,'--lean',args.lean,'--runtime',args.runtime,'--deps',args.deps,'--prepare-only'])
    local=work/'.local'
    source_root=work/'source'/'ZoltraakEVM'
    module=Path('ZkEvm/WordDsl/CallDelegationZero.lean')
    source=subprocess.check_output(['git','-C',str(REPO),'show',f'{META["source_commit"]}:ZoltraakEVM/{module.as_posix()}'],text=True)
    (source_root/module).write_text(source)
    env=dict(os.environ,LEAN_PATH=str(work/'olean'))
    run([args.lean,'-o',work/'olean'/module.with_suffix('.olean'),module],cwd=source_root,env=env)
    export='word-dsl-v2-call-hop-outcomes.json'
    run([args.lean,'--run',HERE/'export-call-hop-outcomes.lean',local/export],cwd=source_root,env=env)
    require_hash(local/export,META['exports'][export])
    for name in META['source_files']:
        (local/name).write_text((HERE/name).read_text().replace(OLD_ENGINE,str(local/'copy-engine-terminals.json')))
    run([sys.executable,local/'make-call-hop-outcomes-fixtures.py'],cwd=work)
    for name,digest in META['fixtures'].items(): require_hash(local/name,digest)
    if args.prepare_only:
        print('Outcome export and both fixture files match the recorded gate.',flush=True)
        return
    require_hash(args.runtime,META['runtime']['sha256'])
    serde=args.deps/'libserde_json-b82b5f58e6e842d8.rlib'
    if not serde.exists(): raise SystemExit('Supply the frozen serde_json dependency directory')
    driver=local/'check-call-hop-outcomes'
    run(['rustc','--edition=2024','-O',driver.with_suffix('.rs'),'--extern',f'rcs={args.runtime}',
        '--extern',f'serde_json={serde}','-L',f'dependency={args.deps}','-o',driver],cwd=work)
    with (local/'check-call-hop-outcomes.log').open('w') as log:
        run([driver],cwd=work,stdout=log,stderr=subprocess.STDOUT)
    actual=json.loads((local/'call-hop-outcomes-proof-report.json').read_text())
    if actual!=META['report']: raise SystemExit('Outcome replay report differs from the recorded gate')
    print('Reproduced nine complete valid proofs, twelve false-proof rejections and all 60 source guards.',flush=True)


if __name__=='__main__': main()
