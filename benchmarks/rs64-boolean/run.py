#!/usr/bin/env python3
"""Run the three-way kernel experiment serially with immutable build/input records."""
import hashlib,json,os,resource,shutil,subprocess,sys,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
OUT=Path(sys.argv[1]).resolve()
OUT.mkdir(parents=True,exist_ok=True)
def sha(p):
 h=hashlib.sha256()
 with open(p,'rb') as f:
  for block in iter(lambda:f.read(1<<20),b''):h.update(block)
 return h.hexdigest()
build=[json.loads(s) for s in (ROOT/'.local/rs64-benchmark-build.jsonl').read_text().splitlines() if s.startswith('{')]
artifacts=[j for j in build if j.get('reason')=='compiler-artifact' and j.get('target',{}).get('name') in ['axis-rmfe-profile','rcs']]
exe=next(Path(j['executable']) for j in artifacts if j.get('executable'))
lib=next(Path(p) for j in artifacts if j['target']['name']=='rcs' for p in j['filenames'] if p.endswith('.rlib'))
snapshot=OUT/'runtime';snapshot.mkdir(exist_ok=True)
for p in [exe,lib]:shutil.copy2(p,snapshot/p.name)
exe=snapshot/exe.name
base=Path('/home/codex/work/lean/ZoltraakEVM/.lake/optimization-pass')
inputs=[base/'combined-circuits.json',base/'nested-success-combined-witness.json']
manifest={'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip(),
 'branch':subprocess.check_output(['git','branch','--show-current'],cwd=ROOT,text=True).strip(),
 'rustflags':'-C target-cpu=native','modes':['rs64','rmfe16','ordinary-current','ordinary'],'cargo_artifacts':artifacts,
 'runtime':[{'path':str(p),'sha256':sha(p),'bytes':p.stat().st_size} for p in [exe,snapshot/lib.name]],
 'inputs':[{'path':str(p),'sha256':sha(p),'bytes':p.stat().st_size} for p in inputs],
 'cpu':subprocess.check_output(['lscpu'],text=True),'address_space_limit_bytes':24<<30,'started_utc':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'runs':[]}
(OUT/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
env=os.environ|{'RAYON_NUM_THREADS':'48','AXIS_BENCH_MODES':'rs64,rmfe16,ordinary-current,ordinary'}
for name,counts,rounds,extra in [
 ('low-visits','1,2,4,8,15,16,17,32,63,64,65,256,1024','7',list(map(str,inputs))),
 ('dense-area','18318,36637,73274','3',[])]:
 available=int(next(s.split()[1] for s in Path('/proc/meminfo').read_text().splitlines() if s.startswith('MemAvailable:')))*1024
 if available<32<<30:raise RuntimeError('less than 32 GiB available; do not start a timed run')
 args=[str(exe),str(OUT/name),counts,rounds,*extra]
 started=time.monotonic()
 with open(OUT/(name+'.log'),'w') as log:
  result=subprocess.run(args,env=env,stdout=log,stderr=log,preexec_fn=cap)
 record={'name':name,'args':args,'returncode':result.returncode,'wall_seconds':time.monotonic()-started,'available_bytes_before':available}
 manifest['runs'].append(record);(OUT/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
 print(json.dumps(record),flush=True)
 if result.returncode:raise RuntimeError(f'{name} failed; see retained log')
manifest['finished_utc']=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime())
(OUT/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
