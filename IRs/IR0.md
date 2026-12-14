# IR0 — local checks and one tagged permutation

## Channel

Fix a set of messages. A channel specifies which messages a local computation may send and receive together. Formally it is a predicate on a pair of finite lists. Lean calls the pair `Bags` and the predicate `Channel`.

## Balance

A pair of lists from a [channel](#channel) is balanced if every message occurs equally often in the two lists. The lists may have different orders. In Lean this is `List.Perm`.

## Acceptance

A [channel](#channel) accepts if at least one pair satisfies both the channel predicate and [balance](#balance). Thus the local predicate determines what can be issued and consumed, and the permutation accounts for every occurrence.

| [Construction](../ZoltraakEVM/ZkEvm/Tagged.lean) | Purpose |
|---|---|
| `Bags.send`, `Bags.receive` | Messages issued and consumed. |
| `Channel` | Predicate specifying which pairs of lists a local check permits. |
| `accepts c` | Some pair allowed by c balances. |
| `combine a b` | Tag both sides by their branch and concatenate them. Projecting the combined balance recovers each independent balance. |

## Cell token

A cell token records a key, timestamp and value within one [store](IR1.md#store). Each access consumes an earlier cell token and issues a replacement.

## Control ticket

A control ticket gives the [hot state](IR4.md#hot-state), [layout](Conformations.md#layout), [tag](Conformations.md#tag), number of preceding [visits](Conformations.md#visit) and number of preceding [commands](IR4.md#command) at the start of a visit.

## Numbered packet

A numbered packet pairs a [command](IR4.md#command) or the final [result](IR4.md#result) with its position in the [execution](IR4.md#execution). The positions count commands from zero, with the result immediately following the last command.

## Combined check

[Slices.target](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L64-L71) checks the local component relations and merges these three balances. [FusionCorrect](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L73-L76) is the open equivalence with separate checks. The control clock rules out disconnected cycles. Packet positions prevent reordering replies when visits are grouped by component.

[The base hierarchy’s bounded adapter](../ZoltraakEVM/Integration/Hierarchy.lean) adds a visit limit per control component, including boot. Resource histories are still checked at a private interface. The model leaves physical token width, helper-row capacity, field encoding and cryptographic implementation open.

[All levels](README.md) · [How IR1 produces cells](IR1-lowering.md)
