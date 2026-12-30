import os,re,subprocess,json
from pathlib import Path
repo=Path('/home/codex/work/lean-agents/word-netlist-importer')
work=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/sha3-be-v1')
source=work/'source'
olean=work/'olean'
lean=Path.home()/'.elan/toolchains/leanprover--lean4---v4.36.0/bin/lean'
env=dict(os.environ,LEAN_PATH=str(olean))
built=set()
def build(module):
 if module in built:return
 relative=Path(*module.split('.')).with_suffix('.lean')
 content=(repo/'ZoltraakEVM'/relative).read_text()
 for dep in re.findall(r'^import (ZkEvm[.\w]*)$',content,re.M): build(dep)
 target=source/relative;target.parent.mkdir(parents=True,exist_ok=True);target.write_text(content)
 output=olean/relative.with_suffix('.olean');output.parent.mkdir(parents=True,exist_ok=True)
 subprocess.run([str(lean),'-o',str(output),str(relative)],cwd=source,env=env,check=True)
 built.add(module)
for module in ['ZkEvm.WordDsl.SpongeBE','ZkEvm.WordDsl.Sha3','ZkEvm.WordDsl.Comparison','ZkEvm.WordDsl.Control','ZkEvm.WordDsl.Memory']:build(module)
output=work/'sha3-sources.json'
subprocess.run([str(lean),'--run',str(repo/'benchmarks/word-chiplets/sha3-replay/export-sha3.lean'),str(output)],cwd=source,env=env,check=True)
print('Exported',len(json.loads(output.read_text())),'sources; dependency modules',len(built))
