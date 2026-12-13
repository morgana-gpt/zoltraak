# IR3 — transactional key-value stores

**Definition 1. Transactional store.** A transaction is an interval of operations whose changes can be kept or undone together. Transactions may nest. At each point the state consists of a visible map and a list of saved maps, with the most recent first. A saved map is called a snapshot.

**Definition 2. Scoped history.** Fix an initial and a final map. Start with the initial map visible and no snapshots. Apply the rules below in order. Accept exactly when the visible map equals the final map and no snapshots remain. Lean calls this predicate `Scope.accepts KV.step`.

IR3 adds [txn start ops stop](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L38) to [IR2](IR2.md). Each occurrence checks a separate scoped history.

| [Command](../ZoltraakEVM/ZkEvm/Store.lean#L42-L67) | Effect |
|---|---|
| `act (read key reply)` | Require the visible value at `key` to equal `reply`. |
| `act (write key value)` | Set `key` to `value` in the visible map. Saved maps stay unchanged. |
| `save` | Push the current map as a snapshot. |
| `release` | Remove the top snapshot, keeping the current map. |
| `restore` | Replace the current map with the top snapshot and remove that snapshot. |

Both closing commands require an open snapshot. Acceptance requires an empty snapshot stack at the end and equality with stop. Writes outside a scope are allowed in IR3. The IR4 compiler encloses its complete transactional history in a root scope.

A child release leaves the parent's snapshot intact. A subsequent parent restore therefore undoes even successful child writes. The history still checks the replies that were visible inside the child.

An IR3 product can express separate transaction domains. IR4 currently exposes one transactional domain and one ordinary shared map. The resource ID of a compiled leaf is represented by its position in the product.

[All levels](README.md) · [Lower IR3 to IR2](IR3-lowering.md)
