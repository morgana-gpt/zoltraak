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

## TSTORE (0x5D)

The successful body charges 100 gas, consumes the key and new value from the stack, and writes the exact owner/generation/key endpoint in namespace 12. The context's static-call flag must be zero. It appends the previous value to the undo journal using header kind 12. Header, key and previous-value cells consume a literal-zero triple at one actual previous timestamp and are written together at the opcode clock. The owned head is consumed and advanced by one; its frontier cannot be later than the opcode clock. Integer overflow of clock, PC or journal head is forbidden.

The packed gas/height subtraction checks both field-boundary carry taps. Insufficient gas cannot borrow from stack height, and insufficient height cannot borrow from paid memory extent. The component has 52 primary words and 89 arithmetic image words. Old KV payload, new stack payload and journal payloads are shared expressions; the append allocates no duplicate value registers.

## Warm and cold SLOAD (0x54)

Slot warmth uses namespace 13 in the same KV interface, indexed by the same owner/generation/key. A successful warm body receives literal value [1,0,0,0] and charges 100 gas. A successful cold body receives literal zero, charges 2100 gas and writes [1,0,0,0]. It journals the previous zero warmth value using header kind 13, so rollback can restore warmth independently of the persistent value in namespace 11. Both static and ordinary contexts permit this readonly persistent load.

These are two conformations with the same opcode byte. Their literal warmth endpoints determine which can match the actual history. There is no independently guessed or committed warm flag. The warm body has 41 primary / 69 arithmetic image words; the cold body has 47 / 84. Cold journal append uses the same triple/head fragment as TSTORE.

## Connected writer and warmth evidence

One complete fragment runs TSTORE, TLOAD and STOP: gas 500 → 300, stack height 3 → 1, with one undo record appended and the loaded result equal to the written value. A second fragment runs cold SLOAD, warm SLOAD and STOP on the same key: gas 3000 → 800, again with one undo record. In this second fixture the persistent value equals the key, so the first result supplies the repeated key without an extra stack-manipulation opcode.

The two proofs pass; five locally valid forged previous-value, journal-time/frontier/head or underpriced-warm controls reject. Two trailing-data controls reject. The 210 TSTORE native boundary cases include zero/max paid memory extent as well as gas, stack height and static mode. Exact layouts, proof sizes and artifact provenance are in [storage-program-validation.json](../benchmarks/word-chiplets/storage-program-validation.json).

The initial journal zero triples and head remain explicit boundary data in these fragments. Their separately implemented typed declaration provider is being integrated; the general scratch provider does not establish the triple/head contract.

## Remaining integration

SSTORE still needs its direct pricing/refund bodies. Successful TSTORE/SLOAD bodies need their completed-next-fault conformations and all dynamic source-fault coverage. Actual journal initialization and global owner/generation freshness remain provider obligations. Persistent-state authentication, transaction signatures and full execution-block validation remain later integration work.
