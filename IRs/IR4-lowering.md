# IR4 → IR3. Immutable call slices

[IR4 commands](IR4.md) · [IR3 target](IR3.md) · [Lowering](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L130-L172) · [Open statements](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L174-L202)

A child may inspect part of its caller's memory. Later the caller may inspect all the data returned by the child, even if the caller asked for only a short copy. How can both parties see an immutable list without allocating another RAMlet?

## Definition 1. Region and snapshot

A region consists of a local RAMlet name, an offset and a length in cells. Its **snapshot** is the list of values at the consecutive addresses starting at that offset, taken when the region is exported. A length of zero gives the empty list. No command supplies the owner's frame identifier.

The [source](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L43-L88) gives each frame its own memory, immutable input and most recent return list. Entry saves the caller and the output destination. The child starts with default memory, an input snapshot and empty returndata. On return the parent regains its original input and receives a new return list. The caller's output area receives only the requested prefix. Faults require empty output. A revert can carry output despite restoring transactional storage.

## Definition 2. Descriptor

A [descriptor](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L90-L114) identifies external root input, the empty list, or a region paired with its owner's frame ID. The lower checker carries the active ID, the next fresh ID and two descriptors. The continuation Stacklet stores the caller ID, saved hot state, application continuation, caller input descriptor and copy destination. The old return descriptor expires on return.

| Command | Lower action |
|---|---|
| Enter | Save the augmented record, checkpoint the shared transaction, issue a fresh child ID and point its input at the caller's region. |
| Leave | Check the saved record, close the checkpoint, restore the caller's input, point its return descriptor at the child's output and perform the prefix copy. |
| Size | Compare the claimed length against the descriptor or the claim-bound root input. |
| In-range local read | Issue a read at (owner, name, offset + index) in the original RAMlet. |
| External input read | Check the claimed value against the root input. |
| Out-of-range input read | Require the default value. |
| Out-of-range return read | Reject the history. An application can check size and take a fault edge. |
| Clear return | Replace the current return descriptor with the empty descriptor. |

The parent is suspended while its input region is visible to a child. A child has retired by the time its output is visible to the parent. Frame IDs are never reused. These lifetime rules are the reason reads may address a different frame. The interface exposes no arbitrary cross-frame reads or writes.

## Definition 3. Projection into histories

A projection keeps operations on one resource in their original order. A read through a descriptor goes into the owner's history, alongside direct accesses. The parent's RAMlet can therefore have reads during the child interval. Only the parent writes to it.

[Emission](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L116-L162) produces two kinds of events. RAM operations go to the family indexed by (frame, name). The other events go through the [base lowering](../ZoltraakEVM/ZkEvm/IR/Context.lean#L71-L81). It checks the augmented continuation stack, numbered cold fields, named Stacklets, ordinary KV and transactional KV. Enter saves a checkpoint. Success releases it. Fault and revert restore it. The root has its own implicit checkpoint.

## Cost and observable behavior

Binding either slice takes constant descriptor space independent of its length. With output length n and destination capacity m the [copy](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L124-L128) issues exactly min(n,m) child reads and the same number of parent writes. Every pair shares its value. The rest of the destination is untouched. A later return read still sees the full length n.

For example, if a child reverts with [1,2,3] and the destination holds [7,7,7] with capacity two, the parent sees [1,2,7] and may still read 3 at return index two. If input and destination overlap, copying starts only after the child exits. Memory expansion, gas checks, physical copy scheduling and authentication of external input lie outside this count.

## Open statements

* **Lifetime.** At each command boundary of a checked run, reading the two descriptors from the current RAMlet maps gives exactly the input and return lists of the corresponding source frame.
* **LoweringCorrect.** For every fixed trace, source acceptance is equivalent to existence of emitted events whose IR3 bundle accepts.

The original [lower43_iff](../ZoltraakEVM/ZkEvm/IR/Context.lean#L103-L111) remains proved for the base language. Its scope excludes the new descriptor invariant.

[All levels](README.md)
