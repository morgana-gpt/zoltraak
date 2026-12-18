# Storage context and direct storage operations

This is the resource interface for word-DSL storage opcode components. An opcode consumes the current execution-control tuple, performs inline stack/context/KV history interactions, charges gas immediately and emits the next control tuple. A KV access does not create a separate execution component. The [linker](Word-DSL-linking.md) matches all of these tuples against their declared providers or explicit statement boundaries.

## Definition 1. Storage owner and generation

A **storage owner** is a 160-bit address represented by three expressions: two complete 64-bit limbs and one checked 32-bit high limb. A **storage generation** is a separate 64-bit identifier supplied by the authenticated frame context. An endpoint key is the combination of its KV namespace, storage owner, storage generation and full 256-bit EVM key. Names do not impose range assumptions.

## Definition 2. Storage context

The current EVM frame stores its **storage context** in cold-frame field 0x102, using namespace 4 and the current frame owner. Its four payload words are [owner_low64, owner_middle64, owner_high32 XOR static·2³², generation64]. The third word is constrained to 33 bits. A checked low-32 slice supplies owner_high32; the remaining bit is an affine expression for the canonical static-call flag. This uses one extracted word and allocates no independent static flag or split-generation reconstruction.

The generation occupies the same fourth word as in the shared [journal header](https://github.com/morgana-gpt/zoltraak/blob/786d1fda8d75b7c8564737f106519d5aebb587ca/ZoltraakEVM/ZkEvm/WordDsl/JournalProtocol.lean#L12-L29). Call-entry and transaction initialization must supply this aligned format. The old context with generation split across two words is a different ABI; no implicit conversion or mixed-format fallback is defined.

## Definition 3. KV endpoint

A **KV endpoint** is [1, kind, owner_low64, owner_middle64, owner_high32, generation64, key₀, key₁, key₂, key₃, timestamp, value₀, value₁, value₂, value₃]. Key and value are four little-endian 64-bit limbs. Persistent storage uses kind 11; transient storage uses kind 12. The exact tuple arity is part of the linker's schema, in addition to every explicit coordinate.

A readonly access receives the previous endpoint and sends the same value at the opcode clock. The previous timestamp must be strictly smaller than that clock. A writer must additionally supply the appropriate rollback-journal interactions; matching a pair of KV tuples alone does not establish that journal discipline.

## TLOAD (0x5C)

The successful body charges 100 gas, replaces the top stack key with the transient value, preserves stack height and paid memory extent, and performs the standard sequential successor fetch. It reads storage-context field 0x102, reads the kind-12 endpoint for that exact owner/generation/key, and advances both histories to the opcode clock. The static-call flag can be either zero or one: TLOAD is readonly.

The component has 39 primary words, 15 chiplet invocations and five receive/send tuple pairs: control, stack, code, storage context and KV. The KV value is already advice authenticated by the endpoint; the stack result and outgoing KV value reuse those same affine expressions. There is no copied four-word result register.

Two complete linked TLOAD/STOP proofs pass for ordinary and static contexts. Eighty-eight native boundary cases cover gas, stack height, all four history timestamps, context width and clock/PC overflow. Six locally valid altered storage value, generation or owner histories are rejected by the fixed statement boundary; both trailing-data controls reject. The machine-readable record is [storage-reads-validation.json](../benchmarks/word-chiplets/storage-reads-validation.json).

These fragments supply the initial context and KV endpoint explicitly as statement data. They do not authenticate an Ethereum state root or initialize a transaction's transient store. Their successful TLOAD body does not provide a completed-next-fault variant; shared source-fault coverage and remaining pessimistic cases are tracked separately in the [migration inventory](Experimental-word-DSL-migration.md).

## Remaining integration

TSTORE, warm/cold SLOAD and SSTORE still need direct bodies and connected journal/pricing evidence. Journal append must consume the literal-zero header/key/previous-value triple at one actual timestamp and write all three together; the shared owned head records its frontier and index. Actual journal initialization and global owner/generation freshness remain provider obligations. Persistent-state authentication, transaction signatures and full execution-block validation remain later integration work.
