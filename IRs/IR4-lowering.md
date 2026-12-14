# IR4 → IR3. Immutable call slices

> This page covers the earlier sequential slice model. See [the current IR4](Core.md#ir4) and [lowering witnesses](Core.md#first-lowering) for the prototype.

[IR4 commands](IR4.md) · [IR3 target](IR3.md) · [Lowering](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L130-L172) · [Open statements](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L174-L202)

A child [frame](IR4.md#frame) may read its input [slice](IR4.md#slice) while its parent is suspended. The parent may read the return slice after the child returns. How can both frames read immutable slices without allocating another [RAMlet](IR1.md#ramlet)?

## Source semantics

On entry, the [source](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L43-L88) takes the child's input [slice](IR4.md#slice) from the parent's input [region](IR4.md#region). The child starts with default memory and an empty return slice. On return the parent regains its original input slice and receives the new return slice. Only the prefix that fits is copied into the destination region. The [outcome](IR4.md#outcome) determines whether a return slice may be nonempty.

## Descriptor

A [descriptor](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L90-L114) identifies the [root input](IR4.md#root-input), the empty list, or a [region](IR4.md#region) paired with its owner's frame ID. The lower checker carries the active ID, the next fresh ID and two descriptors. The private [Stacklet](IR2.md#stacklet) stores the parent ID, [saved pair](IR4.md#saved-pair), parent input descriptor and destination region. The old return descriptor expires on return.

| [Command](IR4.md#command-list) | Lower action |
|---|---|
| `enter` | Push the [saved pair](IR4.md#saved-pair), parent ID, input descriptor and destination, save a [snapshot](IR3.md#snapshot), issue a fresh child ID and point its input at the parent's region. |
| `leave` | Pop the matching [saved pair](IR4.md#saved-pair), parent ID, input descriptor and destination, apply the [outcome](IR4.md#outcome), restore the parent's input, point its return descriptor at the child's output and perform the prefix copy. |
| `inputSize` or `returnSize` | Compare the claimed length against the descriptor or the claim-bound root input. |
| In-range local read | Issue a read at (owner, name, offset + index) in the original RAMlet. |
| External input read | Check the claimed value against the root input. |
| Out-of-range input read | Require the default value. |
| Out-of-range return read | Reject the [trace](IR4.md#trace). An application can check size and take a legal [step](IR4.md#step) establishing the fault. |
| `clearReturn` | Replace the current return descriptor with the empty descriptor. |

The parent is suspended while its input region is visible to a child. A child has retired by the time its output is visible to the parent. Frame IDs are never reused. These lifetime rules are the reason reads may address a different frame. The interface exposes no arbitrary cross-frame reads or writes.

## Projection

A projection keeps operations on one resource in their original order. A read through a [descriptor](#descriptor) goes into the owner's history, alongside direct accesses. The parent's RAMlet can therefore have reads during the child interval. Only the parent writes to it.

[Emission](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L116-L162) produces two kinds of events. RAM operations go to the family indexed by (frame, name). The other events go through the [base lowering](../ZoltraakEVM/ZkEvm/IR/Context.lean#L71-L81). It checks the augmented continuation stack, numbered cold fields, named Stacklets, ordinary KV and transactional KV. Enter saves a [snapshot](IR3.md#snapshot). Success releases it. Fault and revert restore it. The root has its own implicit snapshot.

## Cost and observable behavior

Binding either [slice](IR4.md#slice) takes constant [descriptor](#descriptor) space independent of its length. With output length n and destination capacity m the [copy](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L124-L128) issues exactly min(n,m) child reads and the same number of parent writes. Every pair shares its value. The rest of the destination is untouched. A later return read still sees the full length n.

For example, if a child reverts with [1,2,3] and the destination holds [7,7,7] with capacity two, the parent sees [1,2,7] and may still read 3 at return index two. If input and destination overlap, copying starts only after the child exits. Memory expansion, gas checks, physical copy scheduling and authentication of external input lie outside this count.

## Open statements

* **Lifetime.** At each [command](IR4.md#command) boundary of a checked run, reading the two descriptors from the current RAMlet maps gives exactly the input and return [slices](IR4.md#slice) of the corresponding source frame.
* **LoweringCorrect.** For every fixed [trace](IR4.md#trace), source acceptance is equivalent to existence of emitted events whose IR3 bundle accepts.

The original [lower43_iff](../ZoltraakEVM/ZkEvm/IR/Context.lean#L103-L111) remains proved for the base language. Its scope excludes the new descriptor invariant.

[All levels](README.md)
