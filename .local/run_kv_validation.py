from pathlib import Path
import json,subprocess,os
w=Path.cwd()
with (w/'.local/kv-export.log').open('w') as f:
 for cmd in [['lake','env','lean','--run','ExportWordKvDeclarations.lean',str(w/'.local/kv-sources.json')],['lake','env','lean','--run','../.local/export_kv_program.lean',str(w/'.local/kv-program-sources.json')]]:subprocess.run(cmd,cwd=w/'ZoltraakEVM',stdout=f,stderr=subprocess.STDOUT,check=True)
command=json.load(open(w/'.local/kv-build-command.json'))
with (w/'.local/kv-build.log').open('w') as f:subprocess.run(command,cwd=w,stdout=f,stderr=subprocess.STDOUT,check=True)
with (w/'.local/kv-check.log').open('w') as f:subprocess.run(['.local/check_kv_declarations'],cwd=w,env={**os.environ,'RAYON_NUM_THREADS':'4'},stdout=f,stderr=subprocess.STDOUT,check=True)
print((w/'.local/kv-check.log').read_text())
