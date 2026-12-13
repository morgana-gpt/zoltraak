# IR3 — transactional key-value stores

IR3 retains [IR2](IR2-description.md)'s `stack`, `ram`, `kv`, `both` and `choose` and adds `txn start ops stop`. Each transactional leaf has a current map and its own stack of saved maps. The first map is start and the snapshot stack starts empty.

| [Command](../ZoltraakEVM/ZkEvm/Store.lean#L42-L67) | Effect |
|---|---|
| `act (read k v)` | Check the visible value at k equals v. |
| `act (write k v)` | Update the visible value. Saved maps stay unchanged. |
| `save` | Push the current map as a snapshot. |
| `release` | Remove the top snapshot, keeping the current map. |
| `restore` | Replace the current map with the top snapshot and remove that snapshot. |

Both closing commands require an open snapshot. Acceptance requires an empty snapshot stack at the end and equality with stop. Writes outside a scope are allowed in IR3. The IR4 compiler encloses its complete transactional history in a root scope.

A child release leaves the parent's snapshot intact. A subsequent parent restore therefore undoes even successful child writes. The history still checks the replies that were visible inside the child.

An IR3 product can express separate transaction domains. IR4 currently exposes one transactional domain and one ordinary shared map. The resource ID of a compiled leaf is represented by its position in the product.

[All levels](README.md) · [Lower IR3 to IR2](IR3-lowering.md)
