# IR3 — transactional key-value stores

## Transaction

A transaction is an interval of operations whose changes can be kept or undone together. Transactions may nest.

## Snapshot

A snapshot is the value of a [store](IR1.md#store) when a [transaction](#transaction) begins. A later write leaves that snapshot unchanged.

## Transactional store

A transactional store consists of a visible [store](IR1.md#store) and a list of [snapshots](#snapshot), most recent first.

## Scoped history

A scoped history is a finite list of commands on a [transactional store](#transactional-store). Fix an initial and a final [store](IR1.md#store). Start with the initial store visible and no [snapshots](#snapshot). Apply the rules below in order. Accept exactly when the visible store equals the final store and no snapshots remain. Lean calls this predicate `Scope.accepts KV.step`.

IR3 adds [txn start ops stop](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L38) to [IR2](IR2.md). Each occurrence checks a separate scoped history.

| [Command](../ZoltraakEVM/ZkEvm/Store.lean#L43-L64) | Effect |
|---|---|
| `act (read key reply)` | Require the visible value at `key` to equal `reply`. |
| `act (write key value)` | Set `key` to `value` in the visible store. Snapshots stay unchanged. |
| `act (exchange key expected replacement)` | Check the visible value against `expected` and update it to `replacement`. Snapshots stay unchanged. |
| `save` | Push the visible store as a snapshot. |
| `release` | Remove the top snapshot, keeping the visible store. |
| `restore` | Replace the visible store with the top snapshot and remove that snapshot. |

Both closing commands require a [snapshot](#snapshot). Writes outside a [transaction](#transaction) are allowed in IR3. The IR4 compiler encloses its complete [scoped history](#scoped-history) in a root [transaction](#transaction).

A child release leaves the parent's snapshot intact. A subsequent parent restore therefore undoes even successful child writes. The history still checks the replies that were visible inside the child.

An IR3 [resource program](IR1.md#resource-program) can express separate transaction domains. IR4 currently exposes one transactional domain and one ordinary [shared store](IR4.md#shared-store). The resource ID of a compiled [leaf](IR1.md#leaf) is represented by its position in the [product](IR1.md#product).

[All levels](README.md) · [Lower IR3 to IR2](IR3-lowering.md)
