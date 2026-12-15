# Declared RAMlets and KV

The [EVM resource translator](#evm-resource-translator) expands each EVM request into scalar accesses and checkpoint commands. Its proof sees a snapshot of transactional KV at each checkpoint. A separate [journal theorem](#journal) replaces snapshots with ordinary KV and two private indexed memories. The two descriptions have the same external commands, declarations and acceptance predicate.

## Declaration

A declaration gives the initial and final values of a storage location for the entire execution. [Declarations](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L11-L24) contain two strictly ordered lists.

- A **RAMlet** is a natural-number ID and a list of cells. The list length is its capacity. Cell i gives the initial and final values at offset i. IDs increase strictly. Every RAMlet exists for the entire execution.
- A **KV entry** gives a natural-number key and its initial and final values. Keys increase strictly across all namespaces. Unused entries are allowed subject to the [policy](#policy).

The witness may choose a sufficient capacity in advance. The EVM memory size used for gas and MSIZE stays in the registers. A frame exit can discard references to a RAMlet while retaining its contents for returndata. Keeping a slice immutable requires the translator to prevent conflicting writes while the slice is live.

## Policy

The application supplies a [policy](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L26-L51) and a **boundary**, the data against which the declarations are checked. The policy decodes a key into its kind, supplies the zero value and specifies two predicates. The authentication predicate receives the boundary and the ordered subsequence of persistent entries with both endpoint values. The binding predicate receives the boundary and all declarations. It constrains the remaining inputs and outputs, including RAMlet initialization. The prover cannot change a key's kind.

| Key kind | Initial and final values | Affected by revert |
|---|---|---|
| Immutable | Bound by the application, writes forbidden | No |
| Ordinary | Bound by the application | No |
| Persistent | Authenticated together against the boundary | Yes |
| Transient | Starts at zero, final value checked against execution only unless further constrained | Yes |
| Auxiliary | Bound by the application, for example a refund counter | Yes |

Persistent and transient keys share the same execution and journal rules. Only persistent entries go to the authentication predicate. An implementation may combine storage proofs with the persistent declaration loop.

## Command

A [command](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L53-L75) is one operation at one position in the execution. A read includes its claimed reply. A write includes its new value. An [exchange](IR1.md#history) includes the expected old value and the replacement. It follows the same mutability policy as a write.

| Command | Effect |
|---|---|
| RAM read, write or exchange | Access one cell of a declared RAMlet by ID and offset. The offset must be below capacity. |
| KV read, write or exchange | Access one declared key. The [policy](#policy) selects ordinary or transactional KV. |
| Checkpoint | Save the current transactional KV. |
| Commit | Remove the innermost checkpoint and retain the current values. An outer revert can still undo these changes. |
| Revert | Restore the innermost checkpoint and remove it. RAMlets and ordinary KV are unchanged. |

Commit and revert require a checkpoint. Execution starts and ends without open checkpoints. An EVM translation must account for root effects before the first opcode when the root checkpoint and the live journal differ.

## Trace and acceptance

A **trace** is a list of visits, each containing an ordered list of [commands](#command). All resources use the same logical time (visit index, port index), ordered lexicographically. [Numbered packets](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L137-L148) carry the visits and one trailer containing the boundary and declarations. Permuting packets preserves their logical order.

[Acceptance](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L124-L135) checks the [policy](#policy), declaration membership and bounds. It flattens the trace in logical time order, then selects the RAMlet, ordinary KV and transactional KV commands in that order within each resource. Each resource must run from its declared initial values to its declared final values with every read reply correct. Values outside the declarations are irrelevant because no command can access them.

## Journal

A [journal](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L106-L122) uses one private indexed memory for undo records and another for checkpoint heights. The [expansion](../ZoltraakEVM/ZkEvm/IR/Journal.lean#L19-L34) saves the current undo height at a checkpoint. A write under a checkpoint exchanges the old value for the new value in one access and pushes the key and old value. A revert pops records down to the saved height and writes back the old values directly. Only the outermost commit can discard the whole undo history.

[Protocol equality](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L147-L148) proves that replacing snapshots by this journal preserves acceptance for every message list. The [amortized bound](../ZoltraakEVM/ZkEvm/Lowering/Declared.lean#L150-L160) charges four data-cell accesses per transactional write and one per read, checkpoint, commit or revert. This counts a key and its old value as one undo record. It excludes encoding, height checks, declaration costs and cryptographic constraints.

## Scalar backend

The [inline scalar memory rule](Inline.md#scalar-memory) compiles reads, writes and declarations inside the visits issuing them. The [scalar equality](../ZoltraakEVM/ZkEvm/Lowering/DeclaredMemory.lean#L43-L67) replaces replay with finite memory certificates for RAMlets, ordinary KV, transactional KV, undo records and checkpoint heights. Each projection numbers its accesses by their rank in that projection. The proof preserves the declaration policy and coverage checks.

## EVM resource translator

The [translation witness](../ZoltraakEVM/ZkEvm/EVM/Lowering/Resources.lean#L13-L20) must supply a network and prove the [reduction contract](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L26-L44). Every accepted expansion of a well-formed input must be well formed. An EVM history is valid exactly when some accepted expansion passes the snapshot protocol.

The [link theorem](../ZoltraakEVM/ZkEvm/EVM/Lowering/Resources.lean#L22-L31) proves equivalence to EVM execution given that translation witness and a network implementing the journal protocol. The [scalar EVM lowering](Scalar.md) directly implements word-addressed resources and a per-key journal. It uses its own [declaration rule](Scalar.md#declaration), so this alternate translation witness remains optional. Physical flag sharing, declaration chunk sizes, storage authentication and the encoding of timestamps in the permutation argument remain implementation choices.
