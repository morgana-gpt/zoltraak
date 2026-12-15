# IR3 → IR2. Rollback in bounded visits

[IR3 commands](IR3.md) · [IR2 target](IR2.md) · [Lowering](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L64-L81) · [Proofs](../ZoltraakEVM/ZkEvm/IR/Schedule.lean#L10-L184)

A [restore](IR3.md#scoped-history) can undo every write since the corresponding save. The lowering splits that work into [journal visits](#journal-visit), preserving every reply in the [scoped history](IR3.md#scoped-history).

## Undo record

An undo record pairs a key with the value it held immediately before a write. The undo [Stacklet](IR2.md#stacklet) holds these records newest first. Repeated writes to a key produce distinct records.

## Marker

A marker is the height of the [undo record](#undo-record) Stacklet at a save. The marker [Stacklet](IR2.md#stacklet) holds one marker per open [transaction](IR3.md#transaction). To recover a [snapshot](IR3.md#snapshot), apply inverse writes to the visible [store](IR1.md#store) until the undo Stacklet reaches the corresponding marker. A child release preserves the undo records while the parent transaction remains open.

## Journal visit

A [journal visit](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L12-L36) emits operations on the [store](IR1.md#store), the [undo record](#undo-record) Stacklet and the [marker](#marker) Stacklet. Each kind of journal visit fixes the operation count for each resource.

## Schedule

A [schedule](../ZoltraakEVM/ZkEvm/IR/Rollback.lean#L39-L62) assigns a sequence of [journal visits](#journal-visit) to the commands of a [scoped history](IR3.md#scoped-history) in order. It starts and finishes idle. During a restore it carries the [marker](#marker) until the final height check.

| Journal visit | Visible store | Undo Stacklet | Marker Stacklet |
|---|---|---|---|
| Read | Check reply | — | — |
| Unscoped write or exchange | Perform the requested write or exchange | — | Require height zero |
| Scoped write or exchange | Exchange the old value for the new value | Push (key, old value) | Require positive height |
| Save | — | Check height h | Push h |
| Last release | — | Reset | Pop and check depth zero |
| Nested release | — | — | Pop and check positive remaining depth |
| Begin restore | — | — | Pop marker |
| Undo | Write the popped old value at the popped key | Pop one matching record | — |
| Finish restore | — | Require height equal to marker | — |

A scoped write guesses the old value. A scoped exchange specifies it. Both require the memory token to contain that value.

Begin consumes the restore command. Until finish, the only possible next visits are undo and finish. The final height check fixes the exact number of undo visits, even when two adjacent markers have the same height. No other command can interleave. The marker stack must also pass a final height-zero check at the end of the transaction history.

The IR2 program chooses one schedule and projects the same visits onto all three histories. A guessed record must match the stack pop and the inverse write. The root save and close are ordinary commands in this accounting. Other IR3 leaves pass through unchanged.

## Cost

Let N count commands, B restores, W logged writes, U undo visits, and let L₀ and L₁ be the initial and final undo heights. The [accounting theorem](../ZoltraakEVM/ZkEvm/IR/Schedule.lean#L15-L43) requires a schedule whose two private stacks replay successfully. It gives

    U + L₁ ≤ W + L₀
    visits = N + B + U

Each restore uses its ordinary command visit for begin, plus one finish and one visit per undone write. The inequality may be strict because the last release discards records. From empty, even a restore of a long history keeps total visits at most N + B + W.

The data-access potential is twice the undo height. For an empty initial journal, R reads, Wtotal writes or exchanges and M scope commands, the bound is R + 4 Wtotal + M cell accesses including both Stacklets. An unscoped write actually needs only one cell access. A scoped write spends two immediately and reserves two for an undo. The [per-visit proof](../ZoltraakEVM/ZkEvm/IR/Schedule.lean#L10-L13) bounds each visit by three command slots and two data accesses. Height checks and reset count as commands with no data accesses.

## Equivalence

The [lowering theorem](../ZoltraakEVM/ZkEvm/IR/Schedule.lean#L164-L184) proves that an IR3 program accepts exactly when its scheduled IR2 lowering accepts. The proof [splits each restore](../ZoltraakEVM/ZkEvm/IR/Schedule.lean#L45-L78) of a stack prefix into single pops. It [expands](../ZoltraakEVM/ZkEvm/IR/Schedule.lean#L80-L116) each batch into a schedule and [recovers](../ZoltraakEVM/ZkEvm/IR/Schedule.lean#L121-L162) a batch from any schedule. Both directions preserve map operations and marker order. The [scalar program](Scalar.md#journal) uses its own frame cursor and can skip the root journal.

[All levels](README.md)
