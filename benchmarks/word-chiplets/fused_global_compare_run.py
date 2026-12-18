#!/usr/bin/env python3
"""Cycle full proofs across two warmed BE runtimes, one active at a time."""
import hashlib,json,os,resource,signal,subprocess,sys,time
from pathlib import Path
def interrupted(signum,frame):
 raise KeyboardInterrupt(f'controller interrupted by signal {signum}')
for signum in [signal.SIGINT,signal.SIGTERM]:signal.signal(signum,interrupted)
root=Path(__file__).resolve().parents[2]
reference_path,candidate_path,out=map(Path,sys.argv[1:4]);out=out.resolve();out.mkdir(parents=True,exist_ok=False)
reference=json.loads(reference_path.read_text());candidate=json.loads(candidate_path.read_text())
def sha(p):return hashlib.sha256(Path(p).read_bytes()).hexdigest()
manifest={'scope':__doc__,'driver_source_commit':subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip(),'reference_source_commit':reference['compiled_source_commit'],'candidate_source_commit':candidate['compiled_source_commit'],'reference_manifest_sha256':sha(reference_path),'candidate_manifest_sha256':sha(candidate_path),'runtimes':[],'conditions':[],'address_space_cap_per_child_bytes':24<<30,'allocator':'system','native_workers_per_process':4,'rayon_workers_per_process':4}
binaries={}
for label,runtime in [('reference',reference),('candidate',candidate)]:
 for record in runtime['libraries']:assert sha(record['frozen'])==record['sha256']
 libs={r['target']:r['frozen']for r in runtime['libraries']}
 command=['rustc','--edition','2024','-C','opt-level=3','-C','target-cpu=native',str(root/'benchmarks/word-chiplets/fused_global_compare.rs')]
 for alias,target in [('rcs','rcs'),('parallel','experimental_parallel'),('primitives','experimental_primitives'),('rayon','rayon'),('serde_json','serde_json'),('tracing','tracing'),('leanvm_verifier','verifier')]:command+=['--extern',f'{alias}={libs[target]}']
 for directory in sorted({str(Path(r['frozen']).parent)for r in runtime['libraries']}):command+=['-L',f'dependency={directory}']
 binary=out/f'{label}-prover';command+=['-o',str(binary)];binaries[label]=binary
 build=subprocess.run(command,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True);(out/f'{label}-build.log').write_text(build.stdout)
 manifest['runtimes'].append({'label':label,'libraries':runtime['libraries'],'compile':command,'returncode':build.returncode,'executable_sha256':sha(binary) if build.returncode==0 else None})
 (out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n');assert build.returncode==0,build.stdout
names=['reference_fused','candidate_fused'];environment=os.environ.copy();environment['RAYON_NUM_THREADS']='4'
def cap():resource.setrlimit(resource.RLIMIT_AS,(24<<30,24<<30))
anchors=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-transport-v1/comparison')
all_pairs=0;reference_streams=0
for ordinal,condition in enumerate(['few_large','many_small','skewed','million_add']):
 directory=out/condition;directory.mkdir();processes={};logs={};ready={};samples=[];diagnostics=[];negatives=[];orders=[];usage={}
 def receive(name):
  line=processes[name].stdout.readline()
  if not line:raise RuntimeError(f'child {condition}/{name} closed stdout; inspect its stderr log')
  return json.loads(line)
 def request(name,identifier,salt,trace=False,corruption=None):
  token={'id':identifier,'salt':salt,'trace':trace,'corruption':corruption}
  processes[name].stdin.write(json.dumps(token)+'\n');processes[name].stdin.flush()
  result=receive(name);assert result['id']==identifier;result['backend']=name
  assert result['accepted']==(corruption is None)
  return result
 completed=False
 try:
  for name in names:
   binary=binaries['candidate' if name=='candidate_fused' else 'reference']
   mode='old' if name=='old_rs64'else'fused'
   logs[name]=(directory/f'{name}.stderr').open('w')
   processes[name]=subprocess.Popen([str(binary),str(directory/name),condition,mode],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=logs[name],text=True,bufsize=1,env=environment,preexec_fn=cap)
   ready[name]=receive(name);assert ready[name]['ready'];assert ready[name]['native_workers']==ready[name]['rayon_workers']==4
  for salt in range(5):
   order=[names[(salt+ordinal+position)%2]for position in range(2)];orders.append({'salt':salt,'order':order})
   current={}
   for position,name in enumerate(order):
    result=request(name,f'salt{salt}',salt);result.update(position=position,warmup=salt==0);samples.append(result);current[name]=result
    print(json.dumps({'condition':condition,'backend':name,'salt':salt,'outer_ms':result['outer_ms']}),flush=True)
   assert len({s['checksum_noncryptographic']for s in current.values()})==1
   assert Path(current['reference_fused']['proof_file']).read_bytes()==Path(current['candidate_fused']['proof_file']).read_bytes();all_pairs+=1
   assert Path(current['reference_fused']['proof_file']).read_bytes()==(anchors/condition/'proofs'/f'fused_word-{salt}.proof').read_bytes();reference_streams+=1
  for name in names:
   result=request(name,'diag1',1,trace=True);assert Path(result['proof_file']).read_bytes()==(directory/name/'salt1.proof').read_bytes();result['byte_identical']=True;diagnostics.append(result)
  assert (directory/'reference_fused/diag1.proof').read_bytes()==(directory/'candidate_fused/diag1.proof').read_bytes();all_pairs+=1
  reasons=['wrong_add','wrong_nonce']if condition=='million_add'else['wrong_add','wrong_and','wrong_nonce']
  for reason in reasons:
   current={}
   for name in names:
    result=request(name,f'false-{reason.replace("_","-")}',1,corruption=reason);negatives.append(result);current[name]=result
   assert Path(current['reference_fused']['proof_file']).read_bytes()==Path(current['candidate_fused']['proof_file']).read_bytes();all_pairs+=1
  completed=True
 finally:
  # Reap every child even if cancellation interrupts a proof or another signal
  # arrives during cleanup. Normal EOF preserves successful exit/resource data.
  previous={signum:signal.signal(signum,signal.SIG_IGN)for signum in [signal.SIGINT,signal.SIGTERM]}
  try:
   if not completed:
    for process in processes.values():
     try:os.kill(process.pid,signal.SIGTERM)
     except ProcessLookupError:pass
   for process in processes.values():
    if process.stdin and not process.stdin.closed:
     try:process.stdin.close()
     except (BrokenPipeError,OSError):pass
   pending=dict(processes);deadline=time.monotonic()+5
   while pending:
    for name,process in list(pending.items()):
     pid,status,info=os.wait4(process.pid,os.WNOHANG)
     if pid:
      process.returncode=os.waitstatus_to_exitcode(status)
      usage[name]={'returncode':process.returncode,'peak_rss_kib':info.ru_maxrss}
      process.stdout.close();logs[name].close();del pending[name]
    if pending and time.monotonic()>=deadline:
     for process in pending.values():
      try:os.kill(process.pid,signal.SIGKILL)
      except ProcessLookupError:pass
    if pending:time.sleep(0.01)
  finally:
   for signum,handler in previous.items():signal.signal(signum,handler)
 for name in names:assert usage[name]['returncode']==0;assert sorted(s['position']for s in samples if s['backend']==name and not s['warmup'])==[0,0,1,1]
 report={'scope':__doc__,'condition':condition,'ready':ready,'samples':samples,'diagnostics':diagnostics,'negative_controls':negatives,'cyclic_backend_orders':orders,'child_usage':usage,'warmups_per_backend':1,'measured_salts_per_backend':4,'sampled_complete_proofs':10,'byte_identical_diagnostics':2,'actual_false_proof_rejections':len(negatives)}
 (directory/'report.json').write_text(json.dumps(report,indent=2)+'\n');manifest['conditions'].append({'condition':condition,'child_usage':usage});(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
manifest.update(complete_sampled_proofs=40,byte_identical_diagnostics=8,actual_false_proof_rejections=22,reference_candidate_stream_pairs_identical=all_pairs,retained_reference_streams_identical=reference_streams)
manifest['proof_sha256']={str(p.relative_to(out)):sha(p)for p in out.glob('*/*/*.proof')}
manifest['header_sha256']={str(p.relative_to(out)):sha(p)for p in out.glob('*/*/*.header.json')}
(out/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({k:v for k,v in manifest.items()if isinstance(v,int)}))
