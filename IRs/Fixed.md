# Semantic model with fixed port counts

**Status correction.** This is an AbstractPermCS specification. Its local predicates include arbitrary Lean computation, a universal worker and large trie segments. The port theorem does not establish an efficient executable circuit. The earlier claim that the runnable lowering was complete was incorrect. See the [concrete circuit implementation](Concrete.md) for the replacement and its remaining work.

The [program](../ZoltraakEVM/Integration/Fixed.lean#L10-L14) proves a claim about one EVM message after transaction admission. It takes an initial Ethereum state root and proves the result and final state root. It uses the [AbstractPermCS](../ZoltraakEVM/Integration/Lowering.lean#L11-L30) level of RCS. At this level a component ID fixes the number of messages sent and received. A predicate on these messages defines a legal component visit. The verifier checks one multiset balance for all visits and the [public input](#public-input).

**Theorem.** Fix the cryptographic [precompiles](#precompiles) and the [public input](#public-input) before the claim. Two accepted claims either agree or give distinct byte strings x and y with Keccak(x) = Keccak(y). The [proof](../ZoltraakEVM/Integration/Fixed.lean#L28-L40) extracts x from one execution and y from the other. The only premise for each claim is acceptance by the program.

## Public input

An [admitted message](Roots.md#transaction-input) starts before reversible value transfer or account creation. The caller supplies the creation address when applicable. The [claim](Roots.md#claim) consists of status, remaining gas, output length and final state root.

The [public input](../ZoltraakEVM/ZkEvm/EVM/Fixed/Public.lean#L10-L48) is a multiset. One header contains the initial root, sender, target, amount, gas, input length, call or creation mode, Keccak of the input bytes and the claim. There is one additional packet for each nonzero environment word and each initially warm account or slot. The public encoder hashes the calldata or initcode. A private [image scan](#image-scan) authenticates the words used in execution against this digest.

## Execution

An [execution](../ZoltraakEVM/ZkEvm/EVM/Fixed/Execution.lean#L38-L59) consists of one ordered list of [declarations](#declaration), their opening and update evidence and a finite [scalar trace](../ZoltraakEVM/ZkEvm/EVM/Roots/Replay.lean#L15-L18). Every scalar access must have a declaration. The opening pass and the update pass must both finish. The scalar trace starts at [entry](#entry) and ends at the claimed result.

[Acceptance is equivalent to existence of an execution](../ZoltraakEVM/Integration/Fixed.lean#L16-L20). In the forward direction a numbered chain orders the controller visits and the scalar permutation orders the memory accesses. In the reverse direction the [scheduling proof](../ZoltraakEVM/ZkEvm/EVM/Fixed/Controller.lean#L131-L162) combines the two passes, then the [linking proof](../ZoltraakEVM/ZkEvm/EVM/Fixed/Link.lean#L37-L60) matches the declarations and control endpoints. There is no separate storage assumption in the verifier.

### Entry

[Entry](../ZoltraakEVM/ZkEvm/EVM/Scalar/Engine.lean#L60-L104) resolves code and delegation, applies the reversible transfer, initializes a fresh storage generation for creation, and sets the context and calldata descriptor of the root frame. This takes [at most ten scalar accesses](../ZoltraakEVM/ZkEvm/EVM/Scalar/Bounds.lean#L166-L179). The subsequent [opcode execution](../ZoltraakEVM/ZkEvm/EVM/Fixed/Message.lean#L9-L14) runs each [scalar command](Scalar.md#scalar-command) to completion. [Soundness](../ZoltraakEVM/Integration/Fixed.lean#L42-L53) recovers this terminating execution together with its authenticated initial reads and final root update.

### Declaration

A [declaration](../ZoltraakEVM/ZkEvm/EVM/Fixed/Rows.lean#L10-L50) is a triple (cell, initial value, final value). The controller emits declarations in strictly increasing cell order. The [scalar table](Scalar.md#declaration) consumes them privately. Each initializes and closes one memory history. The number of declarations depends on the execution. No component takes the list as a message.

The [controller](../ZoltraakEVM/ZkEvm/EVM/Fixed/Controller.lean#L55-L115) tracks the public header, previous cell key, current opening operation and [ledger](#ledger). Its numbered control messages make disconnected cycles impossible. The controller can perform the following operations.

| Operation | Effect |
|---|---|
| Plain declaration | Authenticate one [initial value](../ZoltraakEVM/ZkEvm/EVM/Fixed/Public.lean#L93-L108) and apply its persistent change if any |
| Begin image, feed, finish image | Run one [image scan](#image-scan) |
| Begin count, walk, end count | Run one [storage count](#storage-count) and declare the result |

Environment words and warm flags use the matching public packet or their zero default. A nondefault declaration consumes exactly one packet. [Agreement](../ZoltraakEVM/ZkEvm/EVM/Fixed/Public.lean#L62-L76) follows from public multiset equality and unique cell keys. Scratch space and fresh storage start empty. Accounts and generation-zero slots use [trie openings](Roots.md#state-root) against the initial root.

### Image scan

An [image scan](../ZoltraakEVM/ZkEvm/EVM/Fixed/Scan.lean#L22-L73) processes at most 32 bytes per visit. For calldata it emits a word. For code it emits both the raw word and the instruction word with PUSH immediates masked. It carries the remaining PUSH length, first word, offset, size, source and [Keccak state](Scalar.md#accelerator). At the end it verifies the digest and emits code metadata, including any delegation address. A code ID for existing code identifies its digest. Freshly deployed code uses a fresh ID and records its digest in the account header.

### Storage count

A zero-nonce account without code can require an exact occupied-slot count for a later creation check. The [depth-first count](../ZoltraakEVM/ZkEvm/EVM/Fixed/Count.lean#L10-L45) processes one node per walk. At most fifteen siblings can wait at each of 64 levels. Its private control message permits up to 961 pending references, each a depth and either a digest or a short inline child. The number of visits can grow with the entire storage trie.

### Ledger

The [ledger](../ZoltraakEVM/ZkEvm/EVM/Fixed/Commit.lean#L33-L87) holds the current state root and at most one pending owner, account header and storage root. Changed persistent declarations arrive in owner order, with the account header and destruction marker before the slots. A new generation starts at the empty storage root. Superseded slots and slots of a deleted account are skipped. The controller applies each surviving slot edit to the rolling storage root. On an owner change or at the end it writes or deletes the pending account in the state trie.

A [proof segment](../ZoltraakEVM/ZkEvm/EVM/Fixed/Commit.lean#L11-L24) supplies up to 512 RLP node preimages of up to 532 bytes each to a visit. These are local witnesses. A single visit can include an initial account and slot lookup, a change of pending owner and two [single-key trie updates](../ZoltraakEVM/ZkEvm/EVM/Roots/Trie.lean#L98-L137). This conservative limit permits **272,384 bytes** of local node data in one visit. It is a significant cost for a concrete backend.

On [revert or fault](../ZoltraakEVM/Integration/Fixed.lean#L22-L26) the claim must keep the initial root. Initial reads remain authenticated. On success, two executions without a collision agree on their common initial values. [Replay and the frame argument](../ZoltraakEVM/ZkEvm/EVM/Fixed/Execution.lean#L73-L89) then fix the trace and [ordered changes](../ZoltraakEVM/ZkEvm/EVM/Fixed/Rows.lean#L155-L174), even if the private declaration sets differ. Applying the same [commit procedure](../ZoltraakEVM/ZkEvm/EVM/Fixed/Commit.lean#L89-L112) gives the same final root.

## Component IDs and widths

The [port theorem](../ZoltraakEVM/ZkEvm/EVM/Fixed/Link.lean#L62-L68) gives **25 IDs** and bounds both sends and receives by **16 per visit**. These IDs distinguish port counts. An opcode can use several visits and a visit can fuse several transitions.

| ID | Component | Sends | Receives |
|---|---|---:|---:|
| 0 | Controller endpoints | 2 | 2 |
| 1 + 2d + p | Controller step emitting d declarations and consuming p public packets, 0 ≤ d ≤ 2 and 0 ≤ p ≤ 1 | 1 + d | 1 + p |
| 7 | Scalar declaration | 1 | 2 |
| 8 | Scalar control endpoints | 1 | 2 |
| 9 + w | Scalar worker touching w distinct cells, 0 ≤ w ≤ 15 | 1 + w | 1 + w |

The [generic controller table](../ZoltraakEVM/ZkEvm/EVM/Fixed/Chain.lean#L35-L57) reserves six step IDs. Only a plain declaration can consume a public packet, so IDs 2 and 6 are unused. The [worker](Scalar.md#visit) fuses up to 20 transitions. It performs reads and writes through its own ports. The [control message](../ZoltraakEVM/ZkEvm/EVM/Fixed/Compact.lean#L10-L22) allows at most 19 suspended replies. The [restriction proof](../ZoltraakEVM/ZkEvm/EVM/Fixed/Compact.lean#L26-L68) preserves terminating executions.

## Precompiles

[Keccak and identity](Scalar.md#accelerator) are implemented. The [remaining interface](../ZoltraakEVM/ZkEvm/EVM/Scalar/Accelerators.lean#L32-L56) supplies cryptographic precompiles at addresses 1–3, 5–17 and 256, including modular exponentiation. It absorbs input words, supplies a cost and an output handle on success, and serves output words. Both executions in the theorem use the same functions.

## Scope

Width here counts typed ports and bounded records. Counters and identifiers still use mathematical integers. Field encodings, bit bounds and constraint costs belong to the concrete backend. The theorem covers the message and claim defined above. It does not establish transaction admission, fee settlement, or equivalence to Jaune or an independent Ethereum specification. The [earlier authenticator](Roots.md#acceptance) uses a batch trie update. The current proof uses the rolling update directly and makes no equivalence claim between the two algorithms.

[IR reference](README.md) · [Scalar lowering](Scalar.md) · [Earlier batch authenticator](Roots.md)
