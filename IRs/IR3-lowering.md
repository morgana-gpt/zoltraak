# IR3 → IR2. Rollback in bounded visits

[IR3 commands](IR3.md) · [IR2 target](IR2.md) · [Lowering](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L58-L75) · [Open statements](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L91-L112)

A [restore](IR3.md#scoped-history) can undo every write since the corresponding save. The lowering splits that work into [journal visits](#journal-visit), preserving every reply in the [scoped history](IR3.md#scoped-history).

## Undo record

An undo record pairs a key with the value it held immediately before a write. The undo [Stacklet](IR2.md#stacklet) holds these records newest first. Repeated writes to a key produce distinct records.

## Marker

A marker is the height of the [undo record](#undo-record) Stacklet at a save. The marker [Stacklet](IR2.md#stacklet) holds one marker per open [transaction](IR3.md#transaction). To recover a [snapshot](IR3.md#snapshot), apply inverse writes to the visible [store](IR1.md#store) until the undo Stacklet reaches the corresponding marker. A child release preserves the undo records while the parent transaction remains open.

## Journal visit

A [journal visit](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L12-L34) emits operations on the [store](IR1.md#store), the [undo record](#undo-record) Stacklet and the [marker](#marker) Stacklet. Each kind of journal visit fixes the operation count for each resource.

## Schedule

A [schedule](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L37-L56) assigns a sequence of [journal visits](#journal-visit) to the commands of a [scoped history](IR3.md#scoped-history) in order. It starts and finishes idle. During a restore it carries the [marker](#marker) until the final height check.

| Journal visit | Visible store | Undo Stacklet | Marker Stacklet |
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

## Cost

Let N count commands, B restores, W logged writes, U undo visits, and let L₀ and L₁ be the initial and final undo heights. The proposed [accounting theorem](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L91-L99) requires a schedule whose two private stacks replay successfully. It gives

    U + L₁ ≤ W + L₀
    visits = N + B + U

Each restore uses its ordinary command visit for begin, plus one finish and one visit per undone write. The inequality may be strict because the last release discards records. From empty, even a restore of a long history keeps total visits at most N + B + W.

The data-access potential is twice the undo height. For an empty initial journal, R reads, Wtotal writes and M scope commands, the proposed bound is R + 5 Wtotal + M cell accesses including both Stacklets. An unscoped write actually needs only one cell access. A scoped write spends three immediately and reserves two for an undo. The [per-visit statement](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L101-L109) bounds each visit by four command slots and three data accesses. Height checks and reset count as commands with no data accesses.

**Open equivalence.** For every IR3 program, acceptance is equivalent to acceptance of its scheduled IR2 lowering. The original [batch proof](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L67-L72) and [cost proof](../ZoltraakEVM/ZkEvm/IR/Cost.lean#L66-L71) concern the earlier encoding. The new [schedule](#schedule) describes logical visits. A concrete RCS table, field widths and a capacity theorem for that table remain open.

[All levels](README.md)
