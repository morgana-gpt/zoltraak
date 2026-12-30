import subprocess,json,os
from pathlib import Path
w=Path.cwd();lean=w/'ZoltraakEVM'
commands=[['lake','env','lean','--run','ExportWordStorageReads.lean',str(w/'.local/storage-split-reads.json')],['lake','env','lean','--run','ExportWordStorageProgram.lean',str(w/'.local/storage-split-program.json')],['lake','env','lean','--run','ExportWordPersistentStore.lean',str(w/'.local/storage-split-persistent.json')],['lake','env','lean','--run','../.local/export_storage_scope_split.lean',str(w/'.local/storage-split-all.json'),str(w/'.local/storage-admission-fixture.json')]]
with (w/'.local/storage-scope-export.log').open('w') as f:
 for c in commands:subprocess.run(c,cwd=lean,stdout=f,stderr=subprocess.STDOUT,check=True)
base=json.load(open(w/'.local/storage-scope-build-command.json'))
cases=[('.local/check_journal_scope_split.rs','.local/check_journal_scope_split',[]),('.local/storage_scope_split_check.rs','.local/storage_scope_split_check',['.local/storage-split-all.json','.local/storage-admission-fixture.json','.local/storage-scope-validation.json']),('benchmarks/word-chiplets/storage_reads_check.rs','.local/storage_reads_split_check',['.local/storage-split-reads.json','.local/storage-reads-split-validation.json']),('benchmarks/word-chiplets/storage_program_check.rs','.local/storage_program_split_check',['.local/storage-split-program.json','.local/storage-program-split-validation.json']),('benchmarks/word-chiplets/persistent_store_check.rs','.local/persistent_store_split_check',['.local/storage-split-persistent.json','.local/persistent-store-split-validation.json'])]
all_commands=[]
for source,exe,args in cases:
 c=base.copy();c[c.index('.local/storage_scope_split_check.rs')]=source;c[-1]=exe;all_commands.append(c)
 with open(exe+'.build.log','w') as f:subprocess.run(c,stdout=f,stderr=subprocess.STDOUT,check=True)
 with open(exe+'.check.log','w') as f:subprocess.run([exe,*args],env={**os.environ,'RAYON_NUM_THREADS':'4'},stdout=f,stderr=subprocess.STDOUT,check=True)
 print(source,'PASS',flush=True)
Path('.local/storage-scope-all-build-commands.json').write_text(json.dumps(all_commands,indent=2)+'\n')
