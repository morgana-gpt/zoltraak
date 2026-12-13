# IR3 → IR2. Rollback in bounded visits

[IR3 commands](IR3.md) · [IR2 target](IR2.md) · [Lowering](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L58-L75) · [Open statements](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L91-L112)

A single restore can undo every write since a checkpoint. We want each physical visit to have a fixed number of ports while preserving the transactional history, including all replies seen before a revert.

## Definition 1. Representation

Keep the current map and two initially empty Stacklets. An **undo record** pairs a key with its previous value. The undo Stacklet holds these records newest first. A **marker** is the undo height at a save. The marker Stacklet stores one marker per open scope.

To recover a saved map, apply inverse writes in order until the undo height reaches its marker. Repeated writes to a key produce distinct records. A child release preserves these records while its parent remains open.

## Definition 2. Visit and schedule

A [visit](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L12-L34) emits fixed lists of ordinary map, undo and marker operations. Each list has a fixed length for its variant. A [schedule](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L37-L56) consumes the commands in order. It starts and finishes in the idle state. The only other state carries the marker of the restore in progress.

| Visit | Current map | Undo Stacklet | Marker Stacklet |
|---|---|---|---|
| Read | Check reply | — | — |
| Unscoped write | Write | — | Require height zero |
| Scoped write | Read old value, write new value | Push (key, old value) | Require positive height |
| Save | — | Check height h | Push h |
| Last release | — | Reset | Pop and check depth zero |
| Nested release | — | — | Pop and check positive remaining depth |
| Begin restore | — | — | Pop marker |
| Undo | Write the popped old value at the popped key | Pop one matching record | — |
| Finish restore | — | Require height equal to marker | — |

Begin consumes the restore command. Until finish, the only possible next visits are undo and finish. The final height check fixes the exact number of undo visits, even when two adjacent markers have the same height. No other command can interleave. The marker stack must also pass a final height-zero check at the end of the transaction history.

The IR2 program chooses one schedule and projects the same visits onto all three histories. A guessed record must match the stack pop and the inverse write. The root save and close are ordinary commands in this accounting. Other IR3 leaves pass through unchanged.

## Definition 3. Cost

Let N count commands, B restores, W logged writes, U undo visits, and let L₀ and L₁ be the initial and final undo heights. The proposed [accounting theorem](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L91-L99) requires a schedule whose two private stacks replay successfully. It gives

    U + L₁ ≤ W + L₀
    visits = N + B + U

Each restore uses its ordinary command visit for begin, plus one finish and one visit per undone write. The inequality may be strict because the last release discards records. From empty, even a restore of a long history keeps total visits at most N + B + W.

The data-access potential is twice the undo height. For an empty initial journal, R reads, Wtotal writes and M scope commands, the proposed bound is R + 5 Wtotal + M cell accesses including both Stacklets. An unscoped write actually needs only one cell access. A scoped write spends three immediately and reserves two for an undo. The [per-visit statement](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L101-L109) bounds each visit by four command slots and three data accesses. Height checks and reset count as commands with no data accesses.

**Open equivalence.** For every IR3 program, acceptance is equivalent to acceptance of its scheduled IR2 lowering. The original [batch proof](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L67-L72) and [cost proof](../ZoltraakEVM/ZkEvm/IR/Cost.lean#L66-L71) concern the earlier encoding. The new schedule describes logical visits. A concrete RCS table, field widths and a capacity theorem for that table remain open.

[All levels](README.md)
