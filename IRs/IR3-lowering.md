# IR3 → IR2. Lower revert-KV

[IR3 commands](IR3-description.md) · [IR2 target](IR2-description.md) · [Implementation](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L40-L48) · [Equivalence proof](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L67-L72)

A history passes the snapshot check exactly when some [synchronized batches](../ZoltraakEVM/ZkEvm/IR/Journal.lean#L19-L30) pass all three IR2 checks. Other leaves carry through unchanged.

| Command | Current KV | Undo Stacklet | Marker Stacklet |
|---|---|---|---|
| Read | Check reply | — | — |
| Write outside a scope | Write | — | Require height zero |
| Write inside a scope | Read old, write new | Push (key, old) | Require positive height |
| Save | — | Check height h | Push h |
| Release | — | Reset if last scope closes | Pop and check remaining depth |
| Restore | Write back popped values in order | Pop records and check remaining height equals marker | Pop marker |

The marker stack must finish empty.

## Representation and cost

Use a current map, an undo stack of (key, old value) and a checkpoint stack of undo heights. For several stores sharing one transaction domain, use (store ID, key) as the map key and one log for the domain. Independent domains need independent markers.

A scoped write reads the old value, pushes it, then writes the new value. A checkpoint pushes the undo height. Release pops a marker and retains the log while a parent is open. The last release can reset the log height. Restore pops a marker and replays inverse writes newest first down to that height, without logging them. Internal writes must be bound to the popped records.

The invariant recovers **every** saved map by undoing the suffix above its marker. For R reads, W scoped writes, no unscoped writes and U undone entries from an empty log, map traffic is R + 2W + U, at most R + 3W. Count W log pushes, U log pops and the markers separately. A long restore needs helper visits or a separate expansion argument.

[Log.correct](../ZoltraakEVM/ZkEvm/IR/Journal.lean) compiles the snapshot semantics into three synchronized streams, the current map, private undo Stacklet and marker Stacklet. Ending with a nonempty marker stack fails the final height check. The IR4 boundary opens one root scope and closes it on exit. A failed child restores the scoped map while writes to ordinary KV persist.

[Log.cost](../ZoltraakEVM/ZkEvm/IR/Cost.lean) bounds data-cell accesses **including both Stacklets** by R + 5W + M, where M counts saves, releases and restores including the root pair. Each write can pay for three immediate accesses and two future accesses. A restore consumes one undo cell and writes one old value per record. A release can discard remaining credit. This bound excludes metadata, boundary tokens and encoding costs. Each unscoped write adds one map write and a zero-depth check.

[All levels](README.md)
