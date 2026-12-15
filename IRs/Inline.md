# Inlining resource accesses into RCS components

A [client visit](Core.md#component-and-visit) may issue several logical resource messages. An inline lowering replaces each message inside that visit with local checks and permutation ports. A read, for example, consumes the preceding cell value and sends the same value with a new timestamp. The logical read remains available to the proof. It occupies no separate request channel in the compiled RCS.

## Site

A [site](../ZoltraakEVM/ZkEvm/Lowering/Inline.lean#L9-L22) is the witness data for one logical message. It determines that message, a local predicate, a list of sent tokens and a list of received tokens. Each visit supplies one site per output in the original output order. The local checks must hold and the messages reconstructed from those sites must equal the outputs of the original visit.

## Auxiliary visit

An [auxiliary visit](../ZoltraakEVM/ZkEvm/Lowering/Inline.lean#L16-L29) belongs to a separate component family with its own tags, fixed port counts and checks. It can exchange resource tokens with sites and other auxiliary visits. Examples include a declaration loop or undo traversal. The original client's private channels remain disjoint from all resource tokens.

## Resource proof

The [correctness obligation](../ZoltraakEVM/ZkEvm/Lowering/Inline.lean#L31-L43) quantifies over every message list in the [protocol domain](Core.md#protocol), including false claims, and every permutation of that list. The protocol accepts exactly when there exist checked [sites](#site) reconstructing the permuted messages and checked [auxiliary visits](#auxiliary-visit) such that all resource sends and receives balance as multisets.

This proof is independent of which component issued each access. For a particular client, a [layout](../ZoltraakEVM/ZkEvm/Lowering/Inline.lean#L47-L63) must also prove that every valid rewritten visit has the prescribed send and receive counts for its tag.

## Composition

The [compiler](../ZoltraakEVM/ZkEvm/Lowering/Inline.lean#L65-L81) retains the original input and private ports, replaces all logical outputs and adds the auxiliary family. Its private token type is the disjoint union of client tokens and resource tokens. The [visit theorem](../ZoltraakEVM/ZkEvm/Lowering/Inline.lean#L150-L176) separates their balances. In the reverse direction, the proof distributes the sites back to the exact visits that issued their messages.

[Inline.rcs_iff](../ZoltraakEVM/Integration/Lowering.lean#L176-L182) proves that the compiled typed RCS accepts a claim exactly when the original IR4 program accepts it, given the [resource proof](#resource-proof) and layout. [Service linking](Core.md#channel-ownership) remains available for interfaces where a separate message channel is useful.

## Scalar memory

The [scalar protocol](../ZoltraakEVM/ZkEvm/Lowering/InlineMemory.lean#L10-L64) takes a list of distinct keys and initial and final maps that agree outside that list. A key can encode a RAMlet ID and cell offset or a KV namespace and key. A valid input contains one declaration per key and a sequence of accesses numbered from 1, in arbitrary packet order. Every accessed key must be declared.

A token (k, t, v) records key k, timestamp t and value v. For an access at time t the site supplies the preceding timestamp p and old value x. A declaration supplies the final timestamp f.

| Logical output | Receive | Send | Local constraint |
|---|---|---|---|
| Declare k | (k, f, final[k]) | (k, 0, initial[k]) | Endpoint values come from the boundary |
| Read k with reply v | (k, p, x) | (k, t, v) | p < t and x = v |
| Write v to k | (k, p, x) | (k, t, v) | p < t |
| [Exchange](IR1.md#history) u for v at k | (k, p, x) | (k, t, v) | p < t and x = u |

[Scalar correctness](../ZoltraakEVM/ZkEvm/Lowering/InlineMemory.lean#L133-L170) follows from the timestamped cell permutation theorem. [The layout](../ZoltraakEVM/ZkEvm/Lowering/InlineMemory.lean#L174-L196) requires a fixed number of logical outputs per client tag. Each output replaces one send and adds one receive. There are zero auxiliary component IDs in this rule. [The visit budget is preserved](../ZoltraakEVM/ZkEvm/Lowering/InlineMemory.lean#L198-L219), including when a visit issues many accesses.

## Scope

[InlineMemory.rcs_iff](../ZoltraakEVM/Integration/Lowering.lean#L184-L195) applies to clients that establish the scalar protocol domain. The client supplies the declarations and numbered accesses. A declaration loop, if needed, is part of that client and has its own cost.

The [scalar EVM lowering](Scalar.md) uses public per-cell declarations and the [uniform client](Scalar.md#visit). The [authenticated transaction](Roots.md#acceptance) keeps those declarations private and binds them to state roots. The [declared resource protocol](Declared.md#scalar-backend) separately admits scalar certificates.
