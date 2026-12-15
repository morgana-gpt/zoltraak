# Scalar EVM lowering to AbstractPermCS

This page describes the semantic resource implementation. The [concrete circuit implementation](Concrete.md) supplies the replacement path to executable components.

The [fixed-width program](Fixed.md) connects the scalar declarations to initial and final state roots. This page describes its 18 scalar component IDs. The [full table](Fixed.md#component-ids-and-widths) adds seven controller IDs.

The [opcode theorem](../ZoltraakEVM/Integration/Scalar.lean#L35-L43) proves that the compiled program accepts a declared execution exactly when the existing [deterministic units](EVM.md#deterministic-unit) execute with the [scalar command semantics](#scalar-command). This includes child calls, failure recovery and helper loops. The program is fixed for a choice of [accelerators](#accelerator). Each [declaration](#declaration) covers one cell.

## Scalar command

A [scalar command](../ZoltraakEVM/ZkEvm/EVM/Scalar/Commands.lean#L121-L202) implements one request from an opcode body. A command can read or write [cells](#cell), update the [cursor](#cursor) and return a reply. It can also start a [job](#job). The opcode receives its reply after the job finishes.

The [opcode semantics](../ZoltraakEVM/ZkEvm/EVM/Scalar/Semantics.lean#L14-L56) follows the opcode body from request to request. The [interpreter](../ZoltraakEVM/ZkEvm/EVM/Scalar/Run.lean#L9-L19) can suspend and resume. [Correspondence](../ZoltraakEVM/ZkEvm/EVM/Scalar/Opcode.lean#L120-L142) goes in both directions. The [executable theorem](../ZoltraakEVM/Integration/Scalar.lean#L23-L33) quantifies over interpreter fuel. Fuel counts transitions independently of gas and visit grouping.

## Cell

A [cell](../ZoltraakEVM/ZkEvm/EVM/Scalar/Cells.lean#L82-L111) is a key and its value. A key selects one word or one fixed record. The memory permutation carries a key, a timestamp and a value. No memory token contains an array, tree, log list or suspended stack.

| Resource | Key and value |
|---|---|
| Stacklet | Frame ID and stack index select one word |
| RAMlet | Frame ID and aligned word index select one word |
| Immutable bytes | Region ID and aligned word index select one word |
| Code | Code ID and word index select raw bytes or instruction bytes |
| Cold frame data | Frame ID selects context, calldata or return descriptor. Depth selects one saved continuation |
| Account | Address selects nonce, balance, code ID, deployment digest, storage generation and [storage occupancy](Roots.md#witness) |
| Persistent storage | Address, generation and slot select one word. Original storage uses address and slot |
| Transaction state | Separate keys select transient slots, warm flags, lifecycle flags, log count or refund |
| Undo | Trail index selects one transaction key and its previous value |
| Log | Log index selects owner and lengths. Topic or data position selects one word |

## Cursor

The [cursor](../ZoltraakEVM/ZkEvm/EVM/Scalar/Cells.lean#L116-L121) carries the active frame ID, stack height, code descriptor, depth, undo height, next fresh ID and root creation mode. A [pop](../ZoltraakEVM/ZkEvm/EVM/Scalar/Cells.lean#L171-L182) reads one word and decreases height. A push writes one word and increases height. Popped cells can remain allocated.

[Entering a child](../ZoltraakEVM/ZkEvm/EVM/Scalar/Commands.lean#L87-L119) saves the parent cursor fields, continuation and undo mark. The child gets a fresh ID. Calldata can reference the suspended parent's RAM. Return data can reference the completed child's RAM. Neither frame writes to the referenced region while it serves as that immutable input. Frame IDs are never reused.

## Journal

Each [nested mutation](../ZoltraakEVM/ZkEvm/EVM/Scalar/Journal.lean#L15-L32) appends one undo record and writes one key. A child revert pops records down to its frame mark. On [success](../ZoltraakEVM/ZkEvm/EVM/Scalar/Commands.lean#L107-L119) an inner child retains records for a possible enclosing revert. Returning to the root discards the trail. Root writes bypass the undo log because a root revert selects the initial [state root](Fixed.md#ledger). Ordinary RAM and stack writes bypass the journal. [Account initialization](../ZoltraakEVM/ZkEvm/EVM/Scalar/Journal.lean#L99-L103) switches to a fresh storage generation, so reverting it can restore a header without copying storage.

The [initial state](../ZoltraakEVM/ZkEvm/EVM/Scalar/Input.lean#L41-L70) opens the live journal. On root failure the observable journal selects the caller's pre-transfer checkpoint. The physical final map also includes scratch space and unreachable cells. It is a different object from the observable journal.

## Job

A [job](../ZoltraakEVM/ZkEvm/EVM/Scalar/Commands.lean#L41-L85) is the remaining work of a suspended command. [Loop progress](../ZoltraakEVM/ZkEvm/EVM/Scalar/Loops.lean#L80-L97) proves that every iteration returning another job decreases its rank by exactly one.

| Job | One iteration |
|---|---|
| [Copy](../ZoltraakEVM/ZkEvm/EVM/Scalar/Memory.lean#L57-L73) | Read at most two aligned source words and update one destination word. Mask partial endpoints. Traverse backwards for an overlapping move to a higher address |
| [Revert](#journal) | Read one undo record and restore its key |
| [Code indexing](../ZoltraakEVM/ZkEvm/EVM/Scalar/Memory.lean#L82-L121) | Process 32 bytes, carry the PUSH countdown, store the raw word and a word with immediate bytes masked to STOP |
| [Hash or cryptographic precompile](#accelerator) | Stream a zero-padded word. Native calls have a finalization transition |

## Visit

A [visit](../ZoltraakEVM/ZkEvm/EVM/Scalar/Fusion.lean#L11-L21) combines 1 to 20 adjacent transitions touching at most 15 distinct cells in total. Each individual transition [fits in 15 accesses](../ZoltraakEVM/ZkEvm/EVM/Scalar/Bounds.lean#L161-L192), so a singleton visit always suffices. Intermediate control values stay inside the visit. A [suspension](../ZoltraakEVM/ZkEvm/EVM/Scalar/Engine.lean#L20-L58) retains the opcode entry, a bounded reply prefix and an optional job. Replaying the prefix reconstructs the continuation without repeating resource effects. A completed opcode uses at most 19 replies.

A visit emits one [exchange](IR1.md#history) per distinct cell. It consumes the first value and emits the last value. All intervening reads and writes must follow the local execution. The [exact width](../ZoltraakEVM/ZkEvm/Lowering/Exchange.lean#L74-L96) is the number of distinct keys, including read-only keys. The [two directions](../ZoltraakEVM/ZkEvm/Lowering/Exchange.lean#L98-L114) preserve both endpoints. [Packing and unpacking](../ZoltraakEVM/ZkEvm/EVM/Scalar/Fusion.lean#L51-L107) preserve declaration coverage and execution across visits.

The [component table](../ZoltraakEVM/ZkEvm/Lowering/OpenClient.lean#L102-L123) has 18 IDs. Each control ticket contains the visit number, next scalar timestamp and control value.

| Component | IDs | Sends | Receives |
|---|---:|---:|---:|
| Control endpoints | 1 | 1 | 2 |
| [Declaration](#declaration) | 1 | 1 | 2 |
| Worker touching w distinct cells | 16 for 0 ≤ w ≤ 15 | 1 + w | 1 + w |
| Separate read or write | 0 | 0 | 0 |

These IDs group transitions by width. This layout gives a correctness proof and port bounds. It leaves [packed opcode dispatch](EVM-lowering.md#packed-dispatch), specialized alignment conformations and field constraint costs open.

## Declaration

A [declaration](../ZoltraakEVM/ZkEvm/Lowering/PublicMemory.lean#L11-L33) supplies a key and its initial and final values in one packet. This packet is public for the standalone scalar table and private in the [fixed-width program](Fixed.md#declaration). The visit sends the initial token at time zero and receives the final token. A valid boundary requires unique keys and unchanged values outside the declarations. [Coverage](../ZoltraakEVM/ZkEvm/Lowering/PublicMemory.lean#L126-L148) follows from balance because each access consumes a strictly earlier token for its key. The [fixed-boundary theorem](../ZoltraakEVM/Integration/Scalar.lean#L9-L21) checks precisely this public statement.
The [opcode theorem](../ZoltraakEVM/Integration/Scalar.lean#L35-L43) allows any valid finite cover tied to the supplied initial and final maps.

## Accelerator

[Keccak-256](../ZoltraakEVM/ZkEvm/EVM/Fixed/Keccak.lean#L27-L65) has 25 lanes of 64 bits and a byte offset below 136. A [word step](../ZoltraakEVM/ZkEvm/EVM/Scalar/Memory.lean#L94-L121) absorbs up to 32 bytes. Finalization applies Ethereum padding and one permutation. [Streaming agreement](../ZoltraakEVM/ZkEvm/EVM/Fixed/Keccak.lean#L70-L81) relates the word fold to the byte view, including the partial last word.

[Identity](../ZoltraakEVM/ZkEvm/EVM/Scalar/Commands.lean#L165-L175) charges 15 + 3 ⌈size / 32⌉ and copies the input to the child RAMlet before returning. This keeps the result stable if the caller overwrites the input. The [precompile interface](../ZoltraakEVM/ZkEvm/EVM/Scalar/Accelerators.lean#L32-L56) reserves opaque handles for the cryptographic precompiles. Their cost, result length and output words remain obligations of the chosen accelerator. The fixed device configuration uses the same Keccak implementation for CREATE, code and trie hashing.

## Scope of equivalence

The opcode bodies are shared with [EVM message execution](EVM.md). The resource representation is new. A formal simulation against the previous collection-based handler remains open. In particular, loading code can allocate a fresh ID for identical bytes, and the final map retains dead frame cells. A comparison should project observable values and account for ID renaming. The [bank prototype](Backend.md) remains available as a separate reference.
