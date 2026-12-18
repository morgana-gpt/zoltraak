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

The initial journal zero triples and head remain explicit in those retained fragments. The [typed journal provider](Word-DSL-journal-declarations.md) now separately closes both storage sequences and a sixteen-TSTORE sequence using one authorized channel-108 token, with no external head or per-cell journal endpoints. The general scratch provider does not establish that triple/head contract.

## Definition 4. SSTORE price and refund delta

Let O be the transaction-original value, C the current value, N the requested new value, and w the canonical slot-warmth flag. Equality compares all four limbs. The warm base charge is 100 if C = N or O ≠ C; otherwise it is 20000 when O = 0, and 2900 when O ≠ 0. The complete charge is the warm base plus 2100 when w = 0.

The signed refund delta is defined by these cases:

- If C = N, the delta is zero.
- If C ≠ N and O = C, the delta is 4800 exactly when O ≠ 0 and N = 0; otherwise it is zero.
- If C ≠ N and O ≠ C, subtract 4800 when O ≠ 0 and C = 0, add 4800 when O ≠ 0 and N = 0, and add a reset refund when N = O. That reset refund is 19900 for O = 0 and 2800 otherwise.

The actual delta lies between −4800 and 19900. Its carrier is the corresponding 64-bit two's-complement word. The helper computes exact OR reductions for six equality/zero flags, then constrained integer additions/subtraction and field selections on canonical flags. It never substitutes an XOR checksum or field fingerprint for full-width equality. Its callable signature is thirteen words in (O[4], C[4], N[4], w) and three out (charge, signed delta, C-equals-N).

## SSTORE (0x55) conformations

There are four successful bodies: warm/cold crossed with changed/unchanged. All check static mode is disabled, gas is strictly greater than 2300, stack height is between 2 and 1024, and the full charge fits the remaining gas. The gas sentry checks the bit-32 carry of a packed subtraction directly, without extracting a separate gas word. Packed charge subtraction also prevents borrowing across gas, height and paid memory fields.

An unchanged body uses the requested new stack value directly as its incoming current-KV payload. History matching therefore certifies C = N without another four-word advice vector or equality circuit. It charges 100 warm or 2200 cold, and needs no original-value read, refund-counter access or pricing call. A cold unchanged body still journals the slot-warmth transition.

A changed body supplies original/current/new arguments to the actual pricing helper. Its receipt binds charge and signed delta and binds C-equals-N to literal zero. It updates signed 64-bit refund field 0x103 and rejects signed overflow. It journals the prior persistent value; a cold body also journals prior zero warmth. Every triple is written at the opcode clock, with one actual prior timestamp per triple. Warmth/store undo entries need not have equal prior timestamps.

| Source | Primary words | Arithmetic image words |
| --- | ---: | ---: |
| SSTORE pricing helper | 54 | 129 |
| Warm unchanged | 45 | 87 |
| Cold unchanged | 51 | 102 |
| Warm changed | 71 | 132 |
| Cold changed | 74 | 142 |

Changed-body totals exclude the separate helper visit; both visits and their receipt are included in the linked proofs. These are actual word layouts, not estimates from Boolean widths.

The [validation record](../benchmarks/word-chiplets/persistent-store-validation.json) contains one complete pricing-helper proof covering 128 cases and five connected SSTORE/STOP proofs covering all four bodies, including a negative refund delta. It records 1260 gas/height/static/paid-extent boundaries and six rejected incorrect-result, wrong unchanged-history or forged caller-charge cases. A correspondingly altered public halt-gas claim cannot rescue the forged charge. Initial state, original values, refund fields and journal endpoints remain explicit; this is not state-root authentication or fault completeness.

## Remaining integration

Successful storage bodies still need their completed-next-fault conformations and all dynamic source-fault coverage. Global owner/generation freshness remains an admission obligation. Persistent-state authentication, transaction signatures and full execution-block validation remain later integration work.
