# Worktree preservation, 30 December 2026

This is a maintenance archive for `~/work/lean` and `~/work/lean-agents`.
The summary commit is a dummy merge: it keeps the main checkout's source tree
and adds this inventory. Its parents retain the independent histories. It does
not integrate the different experimental implementations into one implementation.

## What is saved

- 217 checkout snapshots: the main Zoltraak checkout, 211 Zoltraak
  worktrees, and five LeanVM checkouts.
- 299 original local branches and
  280 remote-tracking refs, renamed under
  `maintenance/disk-clean-30-dec-2026/` in the MorganaGPT Zoltraak repository.
- Working and staged versions of both dirty checkouts. The axis-rmfe-subprotocols
  checkout has a separate index snapshot; the modexp-message checkout has its
  unstaged modification saved in its working snapshot.
- 1014 local source/research files and symbolic links,
  including ignored source, scripts, reports, and benchmark output.
- 2292 distinct commits from local reflogs, including work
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
