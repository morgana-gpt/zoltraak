#!/usr/bin/env python3
"""Preserve branch refs and source overlays without changing any checkout/index."""
import collections,hashlib,json,os,pathlib,re,stat,subprocess,tempfile
ROOT=pathlib.Path('/home/codex/work/lean')
OUT=pathlib.Path('/home/codex/work/evm-message-proof-artifacts/maintenance-2026-12-30')
PREFIX='maintenance/disk-clean-30-dec-2026'
SUMMARY='refs/heads/'+PREFIX+'/lean-agents'
ZERO='0'*40

def git(*args,cwd=ROOT,data=None,env=None):
 return subprocess.check_output(['git',*args],cwd=cwd,input=data,env=env)
def load(name): return json.loads((OUT/name).read_text())
def save(name,value): (OUT/name).write_text(json.dumps(value,indent=2,ensure_ascii=False)+'\n')
def label(repo):
 if repo==str(ROOT/'.git'): return 'zoltraak'
 if repo.endswith('/leanvm-keccak-be/.git'): return 'leanvm-keccak'
 return 'leanvm-pcs'
def relative(w): return str(pathlib.Path(w).relative_to(ROOT.parent))
def status(w):
 raw=git('status','--porcelain=v1','-z','--untracked-files=all',cwd=w).split(b'\0'); result=[]; i=0
 while i<len(raw):
  item=raw[i]; i+=1
  if not item: continue
  s=item[:2].decode(); row={'status':s,'path':os.fsdecode(item[3:])}
  if 'R' in s or 'C' in s: row['original_path']=os.fsdecode(raw[i]); i+=1
  result.append(row)
 return result

def filter_reason(row):
 path=row['path']; parts=pathlib.PurePosixPath(path).parts; name=parts[-1].lower()
 if any(p in {'.telegram-outbox','.codex','.git','.cache'} for p in parts): return 'session or cache data'
 if any(p in {'target','node_modules','__pycache__'} or p.endswith('-target') for p in parts): return 'build output'
 if re.search(r'\.(?:olean|ilean|trace)(?:\.hash)?$',name): return 'compiled Lean output'
 if name.endswith(('.asm','.TAG')) or name=='cachedir.tag': return 'generated assembly or cache marker'
 if row['type']=='symlink': return None
 if name.endswith('.jsonl'):
  if any(s in name for s in ['build','cargo','compiler','codegen']): return 'compiler diagnostics'
  try:
   first=(pathlib.Path(row['worktree'])/path).open('rb').readline()
   if b'"reason":"compiler-' in first or b'"reason": "compiler-' in first: return 'compiler diagnostics'
  except OSError: pass
 if name.endswith('.json'):
  try: value=json.loads((pathlib.Path(row['worktree'])/path).read_bytes())
  except (ValueError,OSError): return None
  first=value[0] if isinstance(value,list) and value else value
  if isinstance(first,dict):
   if 'circuit' in first or 'circuits' in first: return 'generated circuit export'
   if 'frames' in first and 'claim' in first: return 'generated witness dump'
   if 'components' in first and 'version' in first and 'entry' in first: return 'generated linked program'
  if re.search(r'(?:^|[-_])(sources?|layouts?|linked|circuits?)(?:[-_.]|$)',name): return 'generated circuit or layout export'
  if name in {'frames.json','witness.json'} or name.endswith('-witness.json'): return 'generated witness dump'
 return None

def file_entry(path):
 st=path.lstat()
 if stat.S_ISLNK(st.st_mode): mode='120000'; data=os.fsencode(os.readlink(path))
 elif stat.S_ISREG(st.st_mode): mode='100755' if st.st_mode&0o111 else '100644'; data=path.read_bytes()
 else: raise RuntimeError('Not a source file: '+str(path))
 oid=git('hash-object','-w','--stdin',data=data).decode().strip()
 return mode,oid,len(data)

def overlay(base,updates):
 if not updates: return base
 fd,name=tempfile.mkstemp(prefix='lean-maintenance-index-'); os.close(fd); os.unlink(name)
 env=dict(os.environ,GIT_INDEX_FILE=name)
 try:
  git('read-tree',base,env=env)
  records=[]
  for path,mode,oid in sorted(updates): records.append((mode+' '+oid+'\t').encode()+os.fsencode(path)+b'\0')
  git('update-index','-z','--index-info',env=env,data=b''.join(records))
  return git('write-tree',env=env).decode().strip()
 finally:
  for path in [name,name+'.lock']:
   try: os.unlink(path)
   except FileNotFoundError: pass

def commit(tree,parents,message):
 return git('commit-tree',tree,*sum((['-p',p] for p in parents),[]),data=(message+'\n').encode()).decode().strip()

def main():
 audit=load('audit-initial.json'); allrefs=load('all-refs-initial.json'); rows=load('untracked-candidates.json')+load('extra-untracked-candidates.json')
 assert not git('for-each-ref','--format=%(refname)','refs/heads/'+PREFIX).strip(), 'Maintenance refs already exist'
 # Validate that no checkout changed since inventory.
 for work in audit:
  assert git('rev-parse','HEAD',cwd=work['worktree']).decode().strip()==work['head'], work['worktree']
  assert status(work['worktree'])==work['changes'], work['worktree']
 mappings=[]
 for ref in allrefs:
  kind=ref['ref'].split('/')[1]; tail='/'.join(ref['ref'].split('/')[2:]); repo=label(ref['repository'])
  if kind=='tags': dest='refs/tags/'+PREFIX+'/'+repo+'/'+tail
  else: dest='refs/heads/'+PREFIX+'/'+{'heads':'branches','remotes':'remote-tracking'}.get(kind,'other-'+kind)+'/'+repo+'/'+tail
  mappings.append({'repository':repo,'original_ref':ref['ref'],'object':ref['object'],'published_ref':dest})
 candidates=collections.defaultdict(list); excluded=[]
 for row in rows:
  reason=filter_reason(row)
  if reason: excluded.append(dict(row,reason=reason))
  else: candidates[row['worktree']].append(row)
 for row in load('large-untracked.json'):
  excluded.append(dict(row,reason='large generated circuit export'))
 worktrees=[]; overlays=[]
 for i,work in enumerate(audit):
  w=work['worktree']; rel=relative(w); head=work['head']; original=git('rev-parse',head+'^{tree}').decode().strip(); index=git('write-tree',cwd=w).decode().strip(); staged=head
  if index!=original:
   staged=commit(index,[head],'Preserve staged changes: '+rel)
   mappings.append({'repository':label(work['common_dir']),'original_ref':None,'object':staged,'published_ref':'refs/heads/'+PREFIX+'/indexes/'+rel})
  updates=[]; tracked=[]
  names=git('diff','--name-only','--no-renames','-z',cwd=w).split(b'\0')
  for name in names:
   if not name: continue
   path=os.fsdecode(name); f=pathlib.Path(w)/path
   if not os.path.lexists(f): mode,oid,size='0',ZERO,0
   else: mode,oid,size=file_entry(f)
   updates.append((path,mode,oid)); tracked.append({'path':path,'mode':mode,'blob':oid,'bytes':size})
  added=[]
  for row in candidates[w]:
   path=row['path']; mode,oid,size=file_entry(pathlib.Path(w)/path)
   updates.append((path,mode,oid)); added.append({'path':path,'mode':mode,'blob':oid,'bytes':size})
  tree=overlay(index,updates)
  final=staged if tree==index else commit(tree,[staged],'Preserve working source and local research: '+rel)
  dest='refs/heads/'+PREFIX+'/worktrees/'+rel
  mappings.append({'repository':label(work['common_dir']),'original_ref':work['branch'],'object':final,'published_ref':dest})
  worktrees.append({'path':rel,'repository':label(work['common_dir']),'original_branch':work['branch'],'original_head':head,'original_tree':original,'index_tree':index,'index_commit':staged,'working_tree':tree,'snapshot_commit':final,'snapshot_ref':dest,'changes':work['changes'],'working_overlays':tracked,'local_files':added})
  if added or tracked: overlays.extend(dict(x,worktree=rel) for x in added+tracked)
  if (i+1)%50==0: print('Captured',i+1,'of',len(audit),flush=True)
 # Preserve reflog-only work, too. The merge parents retain those commits without
 # creating thousands of individual recovery refs.
 reflog=load('reflog-refs.json')
 roots=sorted({x['object'] for x in mappings}|{x['commit'] for x in reflog})
 # Objects backing refs in this workspace are commits; support annotated tags if
 # present by peeling them for commit ancestry.
 commit_roots=sorted({git('rev-parse',oid+'^{commit}').decode().strip() for oid in roots})
 independent=git('merge-base','--independent',*commit_roots).decode().splitlines()
 main_head=audit[0]['HEAD']; parents=[main_head]+[x for x in independent if x!=main_head]
 stats={'worktrees':len(worktrees),'original_local_branches':sum(x['ref'].startswith('refs/heads/') for x in allrefs),'original_remote_tracking_refs':sum(x['ref'].startswith('refs/remotes/') for x in allrefs),'original_refs':len(allrefs),'snapshot_refs':len(worktrees),'index_refs':sum('/indexes/' in x['published_ref'] for x in mappings),'captured_local_files':sum(len(x['local_files']) for x in worktrees),'modified_tracked_overlays':sum(len(x['working_overlays']) for x in worktrees),'dirty_worktrees':sum(bool(x['changes']) for x in worktrees),'reflog_commit_ids':len({x['commit'] for x in reflog}),'merge_parents':len(parents),'published_refs_including_summary':len(mappings)+1}
 save('archive-worktrees.json',worktrees); save('archive-refs.json',mappings); save('archive-excluded.json',excluded); save('archive-overlays.json',overlays); save('archive-stats.json',stats); save('archive-parents.json',parents)
 print('PREPARED',json.dumps(stats),flush=True)

if __name__=='__main__': main()
