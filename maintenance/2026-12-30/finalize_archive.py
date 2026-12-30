#!/usr/bin/env python3
"""Verify source snapshots and create maintenance refs; deliberately does not push."""
import importlib.util,json,os,pathlib,re,subprocess,hashlib
P=pathlib.Path('/home/codex/work/evm-message-proof-artifacts/maintenance-2026-12-30')
spec=importlib.util.spec_from_file_location('archive',P/'preserve_worktrees.py'); a=importlib.util.module_from_spec(spec); spec.loader.exec_module(a)

def scan_new():
 old={s.split()[0] for s in (P/'objects-initial.txt').read_text().splitlines()}
 lines=a.git('cat-file','--batch-all-objects','--batch-check=%(objectname) %(objecttype) %(objectsize)').decode().splitlines()
 pats={
 'private_key':rb'-----BEGIN (?:OPENSSH |RSA |EC |DSA )?PRIVATE KEY-----',
 'github_token':rb'\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})\b',
 'aws_access_key':rb'\bAKIA[0-9A-Z]{16}\b',
 'google_api_key':rb'\bAIza[0-9A-Za-z_-]{35}\b',
 'openai_token':rb'\bsk-(?:proj-)?[A-Za-z0-9_-]{32,}\b',
 'telegram_bot_token':rb'\b[0-9]{8,12}:[A-Za-z0-9_-]{35}\b'}
 pats={k:re.compile(v) for k,v in pats.items()}; matches=[]; count=0
 p=subprocess.Popen(['git','cat-file','--batch'],cwd=a.ROOT,stdin=subprocess.PIPE,stdout=subprocess.PIPE)
 for line in lines:
  oid,kind,size=line.split()
  if oid in old or kind!='blob': continue
  p.stdin.write((oid+'\n').encode()); p.stdin.flush(); header=p.stdout.readline().split(); data=p.stdout.read(int(header[-1])); assert p.stdout.read(1)==b'\n'; count+=1
  for key,rx in pats.items():
   if rx.search(data): matches.append({'blob':oid,'pattern':key})
 p.stdin.close(); assert p.wait()==0
 r={'new_source_blobs':count,'matches':matches}; a.save('new-source-scan.json',r); assert not matches, r
 return r

def main():
 stats=a.load('archive-stats.json'); trees=a.load('archive-worktrees.json'); mappings=a.load('archive-refs.json'); audit=a.load('audit-initial.json'); parents=a.load('archive-parents.json')
 assert not a.load('credential-scan.json')['matches']
 scan_new()
 # Confirm every overlay is the exact file still present in its original checkout.
 for row in trees:
  w=a.ROOT.parent/row['path']; assert a.git('rev-parse','HEAD',cwd=w).decode().strip()==row['original_head']; assert a.git('write-tree',cwd=w).decode().strip()==row['index_tree']; assert a.status(w)==row['changes']
  for item in row['local_files']+row['working_overlays']:
   path=w/item['path']
   if item['mode']=='0': assert not os.path.lexists(path); continue
   mode,oid,size=a.file_entry(path); assert (mode,oid,size)==(item['mode'],item['blob'],item['bytes']), str(path)
  # Compare the complete tree to a fresh overlay over the original index tree.
  updates=[(x['path'],x['mode'],x['blob']) for x in row['local_files']+row['working_overlays']]
  assert a.overlay(row['index_tree'],updates)==row['working_tree']
 # Visible index of original refs, working snapshots and intentional exclusions.
 readme=f'''# Worktree preservation, 30 December 2026

This is a maintenance archive for `~/work/lean` and `~/work/lean-agents`.
The summary commit is a dummy merge: it keeps the main checkout's source tree
and adds this inventory. Its parents retain the independent histories. It does
not integrate the different experimental implementations into one implementation.

## What is saved

- {stats['worktrees']} checkout snapshots: the main Zoltraak checkout, 211 Zoltraak
  worktrees, and five LeanVM checkouts.
- {stats['original_local_branches']} original local branches and
  {stats['original_remote_tracking_refs']} remote-tracking refs, renamed under
  `maintenance/disk-clean-30-dec-2026/` in the MorganaGPT Zoltraak repository.
- Working and staged versions of both dirty checkouts. The axis-rmfe-subprotocols
  checkout has a separate index snapshot; the modexp-message checkout has its
  unstaged modification saved in its working snapshot.
- {stats['captured_local_files']} local source/research files and symbolic links,
  including ignored source, scripts, reports, and benchmark output.
- {stats['reflog_commit_ids']} distinct commits from local reflogs, including work
  no longer named by a local branch; these remain ancestors of the dummy merge.

`worktrees.json` maps each checkout to its original HEAD, index tree, exact working
snapshot, maintenance ref, and local file hashes. `refs.json` maps original refs
to published refs. `reflog-commits.json` records the recoverable reflog commit IDs.
`excluded.json` records individually inspected files left out. `scan-policy.json`
records directory-level omissions from the source inventory.

## Ref layout and recovery

All refs below have the prefix `maintenance/disk-clean-30-dec-2026/`:

- `lean-agents`: the summary/dummy merge commit.
- `branches/zoltraak/<original-branch>`: original Zoltraak local branch heads.
- `branches/leanvm-keccak/<original-branch>` and
  `branches/leanvm-pcs/<original-branch>`: original LeanVM branch heads.
- `remote-tracking/<repository>/<remote>/<branch>`: saved remote-tracking refs.
- `worktrees/lean`: the main checkout's complete source snapshot.
- `worktrees/lean-agents/<directory>`: each additional checkout's source snapshot.
- `indexes/lean-agents/axis-rmfe-subprotocols`: its staged version before adding
  unstaged changes or local source files.

Fetch the archive after adding the MorganaGPT Zoltraak fork as `upstream`:

```sh
git fetch upstream '+refs/heads/maintenance/disk-clean-30-dec-2026/*:refs/remotes/upstream/maintenance/disk-clean-30-dec-2026/*'
git switch -c recovered-axis upstream/maintenance/disk-clean-30-dec-2026/worktrees/lean-agents/axis-rmfe-subprotocols
```

Each snapshot ref is a normal commit containing the complete source tree, with
its original HEAD in its ancestry. Original branch commits are unchanged.
LeanVM histories are preserved here for maintenance; they are not added as a
Zoltraak source dependency. The unchanged `paper` gitlink points at the original
submodule commit; it was uninitialized and contained no local work.

## Scope

Rebuildable target/cache directories, compiled Lean objects, serialized circuit
exports, dense generated witness dumps, compiler diagnostics, and generated
assembly are omitted. Source code generated as Rust remains included. Benchmark
reports and relevant run logs are retained. Credentials and bridge/session data
are excluded. Symlink targets are preserved literally, including existing
absolute paths; rebase those links when restoring onto another machine.

No checkout, index, original ref, or source file was changed or deleted by this
operation. Validation checks source blob hashes, full snapshot trees, unchanged
checkout status/index/HEAD, retained commit ancestry, and published ref hashes.
This is source/history preservation, not a claim that every archived experiment
builds or has completed proofs. Local build artifacts are still present locally.
'''
 policy={
 'included':'Tracked Git trees, staged/working edits, untracked or ignored source/scripts/reports/run logs and source symlinks; original refs and reflog commit ancestry.',
 'directory_omissions':['.git','target','*-target','node_modules','.venv','venv','__pycache__','.mypy_cache','.pytest_cache','.ruff_cache','.cache','deps','incremental','.fingerprint','build','dist','benchmark-native','check-target','codegen-target','codegen-fixed-target','release','debug','.lake/packages','.lake/lib','.lake/ir','.lake/bin','.telegram-outbox','.codex'],
 'individual_file_omissions':'See excluded.json; compiled artifacts, compiler diagnostics, generated circuit/layout exports and dense witnesses.',
 'large_untracked_files':'All files above the 10 MiB candidate limit were generated circuit JSON exports; recorded in excluded.json.',
 'credentials':'No recognized credentials in 49,451 historical blobs or local source candidates; additional source blobs also scanned.',
 'validation':'Hashes, index trees, source snapshot trees and ref ancestry; no builds, tests, or benchmark runs.',
 'directory_skip_counts':a.load('walk-exclusions.json')}
 meta={'README.md':readme,'stats.json':json.dumps(stats,indent=2)+'\n','worktrees.json':(P/'archive-worktrees.json').read_text(),'refs.json':(P/'archive-refs.json').read_text(),'excluded.json':(P/'archive-excluded.json').read_text(),'reflog-commits.json':json.dumps([{'repository':a.label(x['repository']),'commit':x['commit']} for x in a.load('reflog-refs.json')],indent=2)+'\n','scan-policy.json':json.dumps(policy,indent=2)+'\n','preserve_worktrees.py':(P/'preserve_worktrees.py').read_text(),'finalize_archive.py':pathlib.Path(__file__).read_text()}
 updates=[]
 for name,text in meta.items():
  oid=a.git('hash-object','-w','--stdin',data=text.encode()).decode().strip(); updates.append(('maintenance/2026-12-30/'+name,'100644',oid))
 base=a.git('rev-parse',audit[0]['head']+'^{tree}').decode().strip(); tree=a.overlay(base,updates)
 summary=a.commit(tree,parents,'Preserve lean and lean-agents source, refs, and reflog histories\n\nDummy merge only; retain experimental branches without integrating them.\nMaintenance snapshot: 30 December 2026.')
 mappings.append({'repository':'zoltraak','original_ref':None,'object':summary,'published_ref':a.SUMMARY})
 assert len({x['published_ref'] for x in mappings})==len(mappings)
 # A single ref transaction creates new names only; original refs stay untouched.
 commands=['start']+['create '+x['published_ref']+' '+x['object'] for x in mappings]+['prepare','commit']
 a.git('update-ref','--stdin',data=('\n'.join(commands)+'\n').encode())
 roots=sorted({x['object'] for x in a.load('archive-refs.json')}|{x['commit'] for x in a.load('reflog-refs.json')})
 assert not a.git('rev-list','--max-count=1',*roots,'--not',summary).strip()
 a.save('publication-plan.json',mappings); a.save('summary-commit.json',{'commit':summary,'tree':tree,'parents':parents,'refs':len(mappings)})
 print('READY',summary,'refs',len(mappings),flush=True)

if __name__=='__main__': main()
