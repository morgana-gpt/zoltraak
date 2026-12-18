#!/usr/bin/env python3
"""Compile against the frozen staged runtime; serialize isolated measured jobs."""
import argparse,datetime,hashlib,json,os,resource,shutil,subprocess,time
from pathlib import Path
p=argparse.ArgumentParser(description=__doc__);p.add_argument('out',type=Path);p.add_argument('--runtime-manifest',required=True,type=Path);a=p.parse_args()
root=Path(__file__).resolve().parents[2];out=a.out.resolve();out.mkdir(exist_ok=False);runtime=out/'runtime';runtime.mkdir()
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
m=json.loads(a.runtime_manifest.read_text());libs={};records=[]
for r in m['libraries']:
 source=Path(r['frozen']);assert sha(source)==r['sha256'];dest=runtime/source.name;shutil.copy2(source,dest);libs[r['target']]=dest;records.append(dict(r,frozen=str(dest)))
source=root/'benchmarks/word-chiplets/staged_compare.rs';cmd=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(source)]
for alias,name in [('rcs','rcs'),('parallel','experimental_parallel'),('serde_json','serde_json'),('rayon','rayon'),('primitives','experimental_primitives'),('tracing','tracing'),('leanvm_verifier','verifier')]:cmd+=['--extern',f'{alias}={libs[name]}']
cmd+=['-L',f'dependency={runtime}','-o',str(out/'comparison')]
r=subprocess.run(cmd,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/'build.log').write_text(r.stdout);assert r.returncode==0,r.stdout
manifest={'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'runtime_source_commit':m['source_commit'],'runtime_manifest_sha256':sha(a.runtime_manifest),'driver_sha256':sha(source),'compile':cmd,'libraries':records,'environment':{'RAYON_NUM_THREADS':'4'},'address_space_limit_bytes':24<<30,'jobs':[]}
env=os.environ.copy();env['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
for fixture in ['addition','equal_few','equal_many','field_many']:
 for mode in (['old','dense','direct','staged'] if fixture=='addition' else ['dense','direct','staged']):
  command=[str(out/'comparison'),fixture,mode,str(out/f'{fixture}-{mode}')];start=time.monotonic()
  with (out/f'{fixture}-{mode}.log').open('w')as log:
   proc=subprocess.Popen(command,stdout=log,stderr=subprocess.STDOUT,env=env,preexec_fn=cap)
   _,status,usage=os.wait4(proc.pid,0);proc.returncode=os.waitstatus_to_exitcode(status)
  record={'fixture':fixture,'mode':mode,'command':command,'returncode':proc.returncode,'wall_seconds':time.monotonic()-start,'peak_rss_kib':usage.ru_maxrss}
  manifest['jobs'].append(record);(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');print(json.dumps(record),flush=True)
  if proc.returncode:raise SystemExit(proc.returncode)
