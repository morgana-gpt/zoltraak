# IR command reference

Suppose a parent writes 7 to address 12 of RAMlet 0. A child using RAMlet 0 sees the default at address 12, because its frame ID differs. If the parent instead writes 7 to an ordinary shared key, the child sees 7. A child write of 9 to that key survives a revert. For a transactional key the child also sees 7, but reverting restores 7.

[Lean source directory](../ZoltraakEVM/ZkEvm/IR) · [Lowering proofs and costs](../ZoltraakEVM/LOWERINGS.md) · [Jaune alignment](Jaune.md)

## Where to look

Start with [IR4 commands](IR4-description.md) to write an application. Read from IR0 upward to see what each abstraction adds. The number on a lowering page denotes its source level.

| Layer | Command reference | Lowering |
|---|---|---|
| IR4 | [Hot state, local names, cold fields, shared maps and calls](IR4-description.md) | [Resolve names and lifetimes](IR4-lowering.md) |
| IR3 | [Scoped maps and checkpoints](IR3-description.md) | [Compile the undo journal](IR3-lowering.md) |
| IR2 | [Typed Stacklets](IR2-description.md) | [Assign RAM addresses](IR2-lowering.md) |
| IR1 | [RAMlets and ordinary KV](IR1-description.md) | [Issue timestamped cells](IR1-lowering.md) |
| IR0 | [Local constraints and tagged permutations](IR0-description.md) | Target |

## Quick lookup

The following are the three [command constructors](../ZoltraakEVM/ZkEvm/IR/Control.lean#L9-L13).

| Command | Meaning |
|---|---|
| `act request` | Issue one request in the active frame. |
| `enter (hot, continuation)` | Check depth, suspend the caller, open a transactional checkpoint and allocate a fresh frame. |
| `leave (hot, continuation) why` | Match the entire saved pair, resume the parent and retire the child. `success` releases the checkpoint. `reverted` and `fault` restore it. |

The root opens an implicit checkpoint and closes it at the outcome bound to the claim. A root halt is an edge destination. A return value, call policy, and the relation between the saved hot state and the caller's actual state belong to the application rule.

### Requests inside `act`

| [Request](../ZoltraakEVM/ZkEvm/IR/Context.lean#L12-L40) | Operations | Address and lifetime |
|---|---|---|
| `cold op` | `read field value`, `write field value` | One table per frame, numbered fields, initial `coldDefault`. |
| `ram name op` | `read address value`, `write address value` | One RAMlet per (frame, name), natural-number addresses, initial `zero`. |
| `stack name op` | [Stack operations](IR2-description.md) | One initially empty Stacklet per (frame, name). |
| `ordinary op` | `read key value`, `write key value` | Shared map, bound endpoints, survives all rollbacks. |
| `transactional op` | `read key value`, `write key value` | Separate shared map with one nested rollback domain. A parent can undo committed child writes. |

A **local name** is a natural number chosen by the application. RAMlet 0 and Stacklet 0 are distinct. The program cannot specify a frame ID or access the compiler's private stacks. A key can include a store ID to partition a shared map. There is no instruction to enumerate a map, read another frame's locals, or allocate a cross-frame pointer.

## IR3, IR2 and IR1 — what a lowering can emit

These layers describe resource histories. Control continues through the component tickets. Each [Code constructor](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L30) is one check or a way to combine checks.

| Constructor | Available in | Meaning |
|---|---|---|
| `txn start ops stop` | IR3 | [Scoped commands](../ZoltraakEVM/ZkEvm/Store.lean#L42-L67) are `act (read …)`, `act (write …)`, `save`, `release`, `restore`. Check both maps and require all scopes closed. |
| `stack ops` | IR3, IR2 | Check the typed Stacklet operations above from empty. The final stack is private. |
| `ram zero ops` | IR3, IR2, IR1 | Check numbered reads and writes from the default map. The final map is private. |
| `kv start ops stop` | IR3, IR2, IR1 | Check reads and writes against both bound maps, including unchanged untouched keys. |
| `both a b` | IR3, IR2, IR1 | Require both checks with disjoint token namespaces. |
| `choose ok body` | IR3, IR2, IR1 | Supply private advice satisfying a local predicate, then check the corresponding body. |

IR3 exposes explicit IDs through the compiled projections. IR2 replaces each transaction history by a KV history and two private Stacklets. IR1 replaces Stacklets by indexed RAMlet accesses plus height constraints.

## IR0 — what the checker receives

A [channel](../ZoltraakEVM/ZkEvm/Tagged.lean) constrains the lists of tokens it sends and receives. An ordinary access consumes a previous cell and issues a timestamped cell. Read values must agree. [Program.target](../ZoltraakEVM/ZkEvm/IR/Program.lean#L91-L111) combines the resource channels with control tickets and numbered request packets into a single tagged permutation. The tags prevent one resource from satisfying another's obligations.
