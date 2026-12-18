#!/usr/bin/env python3
"""Rebuild the published CALL gate from Git sources and its frozen runtime."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

HERE=Path(__file__).resolve().parent
REPO=HERE.parents[2]
META=json.loads((HERE/'frozen-gate.json').read_text())
OLD_ENGINE='/home/codex/work/evm-message-proof-artifacts/word-chiplets/memory-resources-terminals-v3/memory-resource-sources.json'


def sha(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def require_hash(path,expected):
    actual=sha(path)
    if actual!=expected: raise SystemExit(f'Hash mismatch for {path}: {actual} != {expected}')


def run(arguments,**kwargs):
    print('+',' '.join(str(value) for value in arguments),flush=True)
    subprocess.run([str(value) for value in arguments],check=True,**kwargs)


def imports(text):
    return [word for line in text.splitlines() if line.startswith('import ')
            for word in line.split()[1:] if re.fullmatch(r'ZkEvm(?:\.[A-Za-z0-9_]+)*',word)]


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work-dir',type=Path,required=True,help='Generated data/build directory; never use the repository tree')
    parser.add_argument('--lean',type=Path,default=Path.home()/'.elan/toolchains/leanprover--lean4---v4.36.0/bin/lean')
    parser.add_argument('--runtime',type=Path,default=Path(META['runtime']['path']))
    parser.add_argument('--deps',type=Path,default=Path('/home/codex/work/lean-agents/word-chiplets/.local/word-target/release/deps'))
    parser.add_argument('--prepare-only',action='store_true',help='Regenerate and hash-check source exports/fixtures without native proof runs')
    args=parser.parse_args()
    work=args.work_dir.resolve()
    if work==REPO or REPO in work.parents: raise SystemExit('--work-dir must be outside the repository')
    work.mkdir(parents=True,exist_ok=True)
    local=work/'.local'
    local.mkdir(exist_ok=True)
    for name,digest in META['source_files'].items(): require_hash(HERE/name,digest)
    source_root=work/'source'/'ZoltraakEVM'
    olean_root=work/'olean'
    source_root.mkdir(parents=True,exist_ok=True)
    olean_root.mkdir(exist_ok=True)
    env=dict(os.environ,LEAN_PATH=str(olean_root))
    version=subprocess.check_output([str(args.lean),'--version'],text=True)
    if 'version 4.36.0' not in version: raise SystemExit(f'Expected Lean 4.36.0, got {version.strip()}')
    built=set()
    rebuilt={}

    def build(module):
        if module in built: return
        relative=Path(*module.split('.')).with_suffix('.lean')
        commit=META.get("module_commits",{}).get(module,META["source_commit"])
        content=subprocess.check_output(['git','-C',str(REPO),'show',f'{commit}:ZoltraakEVM/{relative.as_posix()}'],text=True)
        target=source_root/relative
        target.parent.mkdir(parents=True,exist_ok=True)
        unchanged=target.exists() and target.read_text()==content
        if not unchanged: target.write_text(content)
        dependencies=imports(content)
        for dependency in dependencies: build(dependency)
        output=olean_root/relative.with_suffix('.olean')
        output.parent.mkdir(parents=True,exist_ok=True)
        rebuilt[module]=not unchanged or not output.exists() or any(rebuilt[dependency] for dependency in dependencies)
        if rebuilt[module]: run([args.lean,'-o',output,relative],cwd=source_root,env=env)
        built.add(module)

    exporters=['export-call-low-address.lean','export-call-empty.lean','export-call-hop.lean','export-copy-terminals.lean']
    for exporter in exporters:
        for module in imports((HERE/exporter).read_text()): build(module)
    outputs=['word-dsl-v2-call-low-address.json','word-dsl-v2-call-empty.json','word-dsl-v2-call-hop.json','copy-engine-terminals.json']
    for exporter,output in zip(exporters,outputs):
        run([args.lean,'--run',HERE/exporter,local/output],cwd=source_root,env=env)
        if output in META['exports']: require_hash(local/output,META['exports'][output])
    terminals=json.loads((local/'copy-engine-terminals.json').read_text())
    actual={source['name']:hashlib.sha256(json.dumps(source,sort_keys=True,separators=(',',':')).encode()).hexdigest() for source in terminals}
    if actual!=META['copy_terminals']: raise SystemExit('Pinned copy-terminal source records differ from the gate')

    # Original gate sources stay byte-for-byte published. Working copies
    # change only the frozen machine's absolute copy-engine data path.
    for name in META['source_files']:
        content=(HERE/name).read_text()
        (local/name).write_text(content.replace(OLD_ENGINE,str(local/'copy-engine-terminals.json')))
    order=['entry','resolution','prepare','next-fault','delegate','depth','empty','hop']
    for family in order:
        run([sys.executable,local/f'make-call-{family}-fixtures.py'],cwd=work)
        require_hash(local/f'call-{family}-fixtures.json',META['fixture_files'][f'call-{family}-fixtures.json'])
    print('All three frozen exports, two copy terminals and eight fixture stages match the recorded hashes.',flush=True)
    if args.prepare_only: return
    require_hash(args.runtime,META['runtime']['sha256'])
    serde=sorted(args.deps.glob('libserde_json-*.rlib'))
    pinned=args.deps/'libserde_json-b82b5f58e6e842d8.rlib'
    if pinned.exists(): serde=[pinned]
    if len(serde)!=1: raise SystemExit('Supply the frozen dependency directory with its unambiguous serde_json rlib')
    drivers=[('check-call-empty-replay','call-empty-proof-report.json'),
             ('check-call-empty-depth-regression','call-empty-nonempty-depth-regression.json'),
             ('check-call-hop-replay','call-hop-proof-report.json')]
    for driver,report in drivers:
        run(['rustc','--edition=2024','-O',local/f'{driver}.rs','--extern',f'rcs={args.runtime}',
             '--extern',f'serde_json={serde[0]}','-L',f'dependency={args.deps}','-o',local/driver],cwd=work)
        with (local/f'{driver}.log').open('w') as log:
            run([local/driver],cwd=work,stdout=log,stderr=subprocess.STDOUT)
        actual=json.loads((local/report).read_text())
        if actual!=META['reports'][report]: raise SystemExit(f'Replay report differs from the recorded gate: {report}')
    print('Reproduced 30 complete valid proofs, 43 actual false-proof rejections, and every recorded guard/geometry result.',flush=True)


if __name__=='__main__': main()
