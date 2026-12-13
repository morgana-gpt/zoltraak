# IR command reference

Suppose a parent writes 7 to address 12 of RAMlet 0. A child using RAMlet 0 sees the default at address 12, because its frame ID differs. If the parent instead writes 7 to an ordinary shared key, the child sees 7. A child write of 9 to that key survives a revert. For a transactional key the child also sees 7, but reverting restores 7.

[Lean source directory](../ZoltraakEVM/ZkEvm/IR) · [Lowering proofs and costs](../ZoltraakEVM/LOWERINGS.md) · [Jaune alignment](Jaune.md)

## Current compilation process

1. [IR4](IR4.md) specifies legal execution paths. [Conformations](Conformations.md) assign each step a fixed-port implementation and bind its ordered commands to numbered packets.
2. [Slice lowering](IR4-lowering.md) turns immutable call buffers into reads through frame-owned descriptors and routes operations to IR3 histories.
3. [Journal lowering](IR3-lowering.md) expands restores into bounded visits. [Stack lowering](IR2-lowering.md) and [cell lowering](IR1-lowering.md) produce the resource messages.
4. [IR0](IR0.md) checks one tagged balance for control, packets and resources.

**Proof status.** The extended path is implemented as Lean relations. Its [new statements](Obligations.md) are propositions awaiting proofs. The [proved base hierarchy](../ZoltraakEVM/LOWERINGS.md) is retained separately.

## Where to look

Start with [IR4 commands](IR4.md) to write an application. Read from IR0 upward to see what each abstraction adds. The number on a lowering page denotes its source level.

| Layer | Command reference | Lowering |
|---|---|---|
| IR4 | [Hot state, local names, cold fields, shared maps and calls](IR4.md) | [Resolve names and lifetimes](IR4-lowering.md) |
| IR3 | [Scoped maps and checkpoints](IR3.md) | [Compile the undo journal](IR3-lowering.md) |
| IR2 | [Typed Stacklets](IR2.md) | [Assign RAM addresses](IR2-lowering.md) |
| IR1 | [RAMlets and ordinary KV](IR1.md) | [Issue timestamped cells](IR1-lowering.md) |
| IR0 | [Local constraints and tagged permutations](IR0.md) | Target |

## Quick lookup

A **region** names a RAMlet in the current frame and gives a starting offset and length in cells. A **slice** is the immutable list captured from such a region. The input slice is calldata. The return slice is the most recent returndata, initially empty.

| [Command](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L8-L24) | Meaning |
|---|---|
| `act request` | Issue one resource request in the active frame. |
| `enter saved input destination` | Check depth, suspend the caller, save the destination, checkpoint the transaction and start a fresh frame with the input slice. |
| `leave saved outcome output` | Match the saved pair, retire the child and resume the parent. Replace returndata with the output slice and copy the prefix that fits in the destination. |
| `inputRead index reply` | Check the input value, using the RAM default beyond the end. |
| `returnRead index reply` | Require an in-range index and check the returned value. |
| `inputSize length` | Check the exact input length. |
| `returnSize length` | Check the entire returned length, including any uncopied suffix. |
| `clearReturn` | Discard the previous return buffer, for instance on a call attempt that never enters a child. |

`saved` pairs a hot state with an application continuation. Success releases the checkpoint. Revert and fault restore it. A fault requires zero output length. A revert may return data. The root has an implicit checkpoint closed by the outcome specified for the claim. The application binds the saved state, policy, result and any gas or memory expansion checks.

## Requests inside `act`

| [Request](../ZoltraakEVM/ZkEvm/IR/Context.lean#L12-L40) | Operations | Address and lifetime |
|---|---|---|
| `cold op` | `read field value`, `write field value` | One table per frame, numbered fields, initial `coldDefault`. |
| `ram name op` | `read address value`, `write address value` | One RAMlet per (frame, name), natural-number addresses, initial `zero`. |
| `stack name op` | [Stack operations](IR2.md) | One initially empty Stacklet per (frame, name). |
| `ordinary op` | `read key value`, `write key value` | Shared map, bound endpoints, survives all rollbacks. |
| `transactional op` | `read key value`, `write key value` | Separate shared map with one nested rollback domain. A parent can undo committed child writes. |

A **local name** is a natural number chosen by the application. RAMlet 0 and Stacklet 0 are distinct. The program cannot specify a frame ID or access the compiler's private stacks. A key can include a store ID to partition a shared map. There is no instruction to enumerate a map, select another frame's locals directly, or allocate a cross-frame pointer.

## IR3, IR2 and IR1 — what a lowering can emit

These layers describe resource histories. Control continues through the component tickets. Each [Code constructor](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L30) is one check or a way to combine checks.

| Constructor | Available in | Meaning |
|---|---|---|
| `txn start ops stop` | IR3 | [Scoped commands](../ZoltraakEVM/ZkEvm/Store.lean#L42-L67) are `act (read …)`, `act (write …)`, `save`, `release`, `restore`. Check both maps and require all scopes closed. |
| `stack ops` | IR3, IR2 | Check the typed [Stacklet operations](IR2.md) from empty. The final stack is private. |
| `ram zero ops` | IR3, IR2, IR1 | Check numbered reads and writes from the default map. The final map is private. |
| `kv start ops stop` | IR3, IR2, IR1 | Check reads and writes against both bound maps, including unchanged untouched keys. |
| `both left right` | IR3, IR2, IR1 | Require both checks with disjoint token namespaces. |
| `choose allowed body` | IR3, IR2, IR1 | Supply private advice satisfying a local predicate, then check the corresponding body. |

IR3 exposes explicit IDs through the compiled projections. IR2 replaces each transaction history by a KV history and two private Stacklets. IR1 replaces Stacklets by indexed RAMlet accesses plus height constraints.

## IR0 — what the checker receives

A [channel](../ZoltraakEVM/ZkEvm/Tagged.lean) constrains the lists of tokens it sends and receives. An ordinary access consumes a previous cell and issues a timestamped cell. Read values must agree. [Slices.target](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L64-L71) combines the resource channels with control tickets and numbered request packets into a single tagged permutation. The tags prevent one resource from satisfying another's obligations.
