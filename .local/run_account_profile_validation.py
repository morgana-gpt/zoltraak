from pathlib import Path
import json,subprocess,os
w=Path.cwd()
with (w/'.local/account-profile-export.log').open('w')as f:subprocess.run(['lake','env','lean','--run','ExportWordAccountDeclarations.lean',str(w/'.local/account-profile-sources.json')],cwd=w/'ZoltraakEVM',stdout=f,stderr=subprocess.STDOUT,check=True)
with (w/'.local/account-profile-build.log').open('w')as f:subprocess.run(json.load(open(w/'.local/account-profile-build-command.json')),cwd=w,stdout=f,stderr=subprocess.STDOUT,check=True)
with (w/'.local/account-profile-check.log').open('w')as f:subprocess.run(['.local/check_account_declarations'],cwd=w,env={**os.environ,'RAYON_NUM_THREADS':'4'},stdout=f,stderr=subprocess.STDOUT,check=True)
print((w/'.local/account-profile-check.log').read_text())
