import os,re,subprocess
from pathlib import Path
repo=Path('/home/codex/work/lean-agents/word-netlist-importer');work=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/call-empty-touch-v1');source=work/'source';olean=work/'olean'
lean=Path.home()/'.elan/toolchains/leanprover--lean4---v4.36.0/bin/lean';env=dict(os.environ,LEAN_PATH=str(olean));built=set()
def build(module):
 if module in built:return
 relative=Path(*module.split('.')).with_suffix('.lean');original=repo/'ZoltraakEVM'/relative
 content=original.read_text() if original.exists() else subprocess.check_output(['git','show',f'b24ae9997ffd87226417253ed0c442f132b6e37a:ZoltraakEVM/{relative}'],cwd=repo,text=True)
 for dep in re.findall(r'^import (ZkEvm[.\w]*)$',content,re.M):build(dep)
 target=source/relative;target.parent.mkdir(parents=True,exist_ok=True);target.write_text(content);output=olean/relative.with_suffix('.olean');output.parent.mkdir(parents=True,exist_ok=True)
 subprocess.run([str(lean),'-o',str(output),str(relative)],cwd=source,env=env,check=True);built.add(module)
exporter=repo/'benchmarks/word-chiplets/call-touch-replay/export-call-touch.lean'
for module in re.findall(r'^import (ZkEvm[.\w]*)$',exporter.read_text(),re.M):build(module)
subprocess.run([str(lean),'--run',str(exporter),str(work/'touch-sources.json')],cwd=source,env=env,check=True)
print('compiled modules',len(built))
