# Worktree preservation, 30 December 2026

This maintenance archive preserves source/history from `~/work/lean` and
`~/work/lean-agents`. Archived refs are now tags so they do not appear in branch
lists. The sole archive branch is
`maintenance/disk-clean-30-dec-2026/lean-agents`.

That branch retains a dummy merge containing every archived tag commit in its
ancestry. It keeps the main checkout's source tree and adds this inventory;
it does not integrate the different experimental implementations. The previous
branch-based inventory remains in its history.

## What is saved

- 217 checkout snapshots: the main Zoltraak checkout, 211 Zoltraak worktrees,
  and five LeanVM checkouts.
- 299 original local branches and 280 original remote-tracking refs, archived
  as tags in the MorganaGPT Zoltraak repository.
- Working and staged versions of both dirty checkouts. The
  `axis-rmfe-subprotocols` checkout has a separate index snapshot; the
  `modexp-message` checkout has its unstaged modification saved.
- 1014 local source/research files and symbolic links, including ignored source,
  scripts, reports, and benchmark output.
- 2292 distinct local reflog commits, including work no longer named by an
  original branch, retained in the dummy merge's ancestry.
- The pre-existing `rsc` maintenance branch is also preserved as a tag and
  retained in the dummy merge's ancestry.

All 798 converted tags point directly to the exact commits previously named by
their maintenance branches. `tag-migration.json` records every branch-to-tag
mapping. `refs.json` maps original refs to current archival tags. `worktrees.json`
records checkout HEADs, index trees, complete working snapshots, and local file
hashes. `reflog-commits.json` records recoverable reflog IDs. `excluded.json` and
`scan-policy.json` record material outside the source/history backup.

## Tag layout and recovery

Every name below has the tag prefix `maintenance/disk-clean-30-dec-2026/`:

- `branches/zoltraak/<original-branch>`: original Zoltraak local branch heads.
- `branches/leanvm-keccak/<original-branch>` and
  `branches/leanvm-pcs/<original-branch>`: original LeanVM branch heads.
- `remote-tracking/<repository>/<remote>/<branch>`: original remote-tracking refs.
- `worktrees/lean`: the main checkout's complete source snapshot.
- `worktrees/lean-agents/<directory>`: each additional checkout's source snapshot.
- `indexes/lean-agents/axis-rmfe-subprotocols`: its staged version before adding
  unstaged edits and local source files.
- `rsc`: the pre-existing RSC maintenance branch tip.

Fetch these tags after adding the MorganaGPT Zoltraak fork as `upstream`:

```sh
git fetch upstream 'refs/tags/maintenance/disk-clean-30-dec-2026/*:refs/tags/maintenance/disk-clean-30-dec-2026/*'
git switch -c recovered-axis refs/tags/maintenance/disk-clean-30-dec-2026/worktrees/lean-agents/axis-rmfe-subprotocols
```

Each working snapshot is a normal commit with its original checkout HEAD in its
ancestry. Original development branch commits and refs remain unchanged; only
the maintenance archive branch names were replaced. LeanVM histories are saved
for recovery, not added as a Zoltraak dependency. The unchanged `paper` gitlink
points to its original submodule commit; it contained no local work.

## Scope and verification

Rebuildable target/cache directories, compiled Lean objects, serialized circuit
exports, generated witness dumps, compiler diagnostics, and generated assembly
are omitted. Generated Rust source, benchmark reports, and relevant run logs are
included. Credentials and bridge/session data are excluded. Symlinks retain
literal targets, including existing absolute paths; adjust them when restoring
onto another machine.

No checkout, index, or source file was changed or deleted. The initial backup
verified source hashes, complete trees, unchanged checkout status/index/HEAD, and
commit ancestry. Migration publishes and verifies exact tag targets before
deleting maintenance branches, and then checks that only the dummy merge branch
remains in the maintenance namespace. This archive does not claim that every
experiment builds or has completed proofs. Build artifacts remain local.
