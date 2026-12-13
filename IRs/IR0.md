# IR0 — local checks and one tagged permutation

**Definition 1. Channel.** Fix a set of messages. A channel specifies which messages a local computation may send and receive together. Formally it is a predicate on a pair of finite lists. Lean calls the pair `Bags` and the predicate `Channel`.

**Definition 2. Balance.** A pair is balanced if every message occurs equally often in the two lists. The lists may have different orders. In Lean this is `List.Perm`.

**Definition 3. Acceptance.** A channel accepts if at least one pair satisfies both the local predicate and balance. Thus the local predicate determines what can be issued and consumed, and the permutation accounts for every occurrence.

| [Construction](../ZoltraakEVM/ZkEvm/Tagged.lean) | Purpose |
|---|---|
| `Bags.send`, `Bags.receive` | Messages issued and consumed. |
| `Channel` | Predicate specifying which pairs of lists a local check permits. |
| `accepts c` | Some pair allowed by c balances. |
| `combine a b` | Tag both sides by their branch and concatenate them. Projecting the combined balance recovers each independent balance. |

## What the messages establish

* **Cell tokens** bind a key, timestamp and value within one resource. Each access consumes an earlier cell and issues a replacement.
* **Control tickets** bind the hot input, layout, component tag, clock and effect cursor. A continuing visit advances the clock. The terminal visit supplies a result.
* **Numbered packets** bind every completed command and the terminal result to their positions in the ordered execution.

[Program.target](../ZoltraakEVM/ZkEvm/IR/Program.lean#L95-L115) checks the local component relations and merges these three balances. The control clock rules out disconnected cycles. Packet positions prevent reordering replies when visits are grouped by component.

[The bounded adapter](../ZoltraakEVM/Integration/Hierarchy.lean) adds a visit limit per control component, including boot. Resource histories are still checked at a private interface. The model leaves physical token width, helper-row capacity, field encoding and cryptographic implementation open.

[All levels](README.md) · [How IR1 produces cells](IR1_lowering.md)
