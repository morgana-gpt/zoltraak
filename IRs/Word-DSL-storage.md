# Storage context and direct storage operations

This is the resource interface for word-DSL storage opcode components. An opcode consumes the current execution-control tuple, performs inline stack/context/KV history interactions, charges gas immediately and emits the next control tuple. A KV access does not create a separate execution component. The [linker](Word-DSL-linking.md) matches all of these tuples against their declared providers or explicit statement boundaries.

## Definition 1. Storage owner, persistent epoch and transaction scope

A **storage owner** is a 160-bit address represented by two complete 64-bit limbs and a checked 32-bit high limb. An **account epoch** is a full 64-bit identifier distinguishing that owner's persistent storage instances. Current persistent history uses this epoch. A new account instance must receive a fresh epoch from a monotone allocator that is not rolled back; adding one to a restored account header would reuse a discarded instance. Initial epochs may be local ghost labels bound to the admitted initial accounts.

A **transaction scope** is a separate fresh proof-local label below 2^31. It identifies the transaction-local transient, warmth and original-value histories. It is not an EVM transaction hash or nonce, and it does not change when an account epoch changes. The 31-bit bound is an explicit capacity bound on the proof's scope allocator, not a narrowing of an EVM address, slot, value or account epoch. Admission must ensure that scopes are not reused for overlapping resource lifetimes across the combined proof.

## Definition 2. Storage context

The current frame's **storage context** is cold-frame field 0x102 in namespace 4. Its four words are [owner_low64, owner_middle64, owner_high32 XOR static·2³² XOR transaction_scope31·2³³, persistent_epoch64]. No word is added to the hot context. Two checked slices recover owner high32 and the canonical static bit. Removing those low 33 bits and multiplying by X⁻³³ gives the transaction scope as an affine port expression; there is no separate committed scope reconstruction.

`StorageContext.payloadFor` constructs these four words. Frame producers must satisfy `admissionAssertions` and authorize the selected scope and owner epoch. Consumers can use `payloadInputs` and `decodeInstructions` on already owned packets without rereading frame history. Ordinary opcode `instructions` additionally include the strict timestamp check from `historyInstructions`.

The static slice replaces the old range-33 assertion on the packed third word. Consequently every storage opcode gains one named primary result, while the number of chiplet invocations, arithmetic images and resource interactions is unchanged. The previous single-generation cold format is superseded; no implicit conversion is defined.

## Definition 3. KV endpoint and scope selection

A **KV endpoint** is [1, kind, owner_low64, owner_middle64, owner_high32, scope64, key₀, key₁, key₂, key₃, timestamp, value₀, value₁, value₂, value₃]. Keys and values retain all four little-endian 64-bit limbs. The exact tuple arity and every coordinate are bound by the linker.

| Kind | History | Endpoint scope |
| --- | --- | --- |
| 11 | Current persistent storage | [Account epoch](#definition-1-storage-owner-persistent-epoch-and-transaction-scope) |
| 12 | Transient storage | [Transaction scope](#definition-1-storage-owner-persistent-epoch-and-transaction-scope) |
| 13 | Storage-slot warmth | Transaction scope |
| 15 | Immutable transaction-original storage | Transaction scope |

Explicit `persistentHistory`, `transientHistory`, `warmthHistory` and `originalHistory` helpers choose these scopes. `UndoKind` permits persistent, transient or warmth records; `undoHeader` puts the actual corresponding endpoint scope into the header's fourth word. There is no generic ambiguous storage-generation helper.

A readonly access receives the previous endpoint and sends the same value at the opcode clock. The previous timestamp must be strictly smaller than that clock. A writer must additionally supply the appropriate rollback-journal interactions; matching a pair of KV tuples alone does not establish that journal discipline.

## Scope separation validation

The corrected context and storage sources pass Lean checking and all three retained storage proof drivers with distinct transaction scopes and full-width epochs. The rerun includes two TLOAD/STOP proofs, TSTORE/TLOAD/STOP and cold/warm SLOAD/STOP, one pricing proof covering 128 cases, and five SSTORE/STOP fragments. Three additional journal-provider proofs close the two storage sequences and sixteen TSTOREs using the actual scope-specific undo headers. The earlier validation records linked below remain historical snapshots; the corrected rerun and exact source/runtime provenance are recorded in [storage-scope-split-validation.json](../benchmarks/word-chiplets/storage-scope-split-validation.json).

A separate complete 87,080-byte proof has actual SSTORE visits in epochs 2^64 − 2 and 2^64 − 1. Its warmth and immutable-original histories remain in the same transaction scope, and a TSTORE under the first epoch is read by TLOAD under the second. The new persistent epoch has a separate zero initial value; the original value remains the transaction-start value. All four undo records close through the typed journal provider. The frame/context-switch and initial KV boundaries are explicit: this verifies the scope routing, not a CREATE or account-reset producer.

The constructor, decoder and actual read clients also pass 288 native cases with zero/max scope, zero/max epoch, both static flags and full 160-bit owners. Three invalid owner/static/scope admission widths reject. Five fresh proof controls reject swapped endpoint scopes or a locally valid forged transaction-scope context. Scope allocator freshness, transaction-start ordering and account-epoch allocation remain admission obligations.

## TLOAD (0x5C)

The successful body charges 100 gas, replaces the top stack key with the transient value, preserves stack height and paid memory extent, and performs the standard sequential successor fetch. It reads storage-context field 0x102, reads the kind-12 endpoint for that exact owner/transaction-scope/key, and advances both histories to the opcode clock. The static-call flag can be either zero or one: TLOAD is readonly.

The component has 40 primary words, 15 chiplet invocations and five receive/send tuple pairs: control, stack, code, storage context and KV. The KV value is already advice authenticated by the endpoint; the stack result and outgoing KV value reuse those same affine expressions. There is no copied four-word result register.

Two complete linked TLOAD/STOP proofs pass for ordinary and static contexts. Eighty-eight native boundary cases cover gas, stack height, all four history timestamps, context width and clock/PC overflow. Six locally valid altered storage value, generation or owner histories are rejected by the fixed statement boundary; both trailing-data controls reject. The machine-readable record is [storage-reads-validation.json](../benchmarks/word-chiplets/storage-reads-validation.json).

These fragments supply the initial context and KV endpoint explicitly as statement data. They do not authenticate an Ethereum state root or initialize a transaction's transient store. Their successful TLOAD body does not provide a completed-next-fault variant; shared source-fault coverage and remaining pessimistic cases are tracked separately in the [migration inventory](Experimental-word-DSL-migration.md).

## TSTORE (0x5D)

The successful body charges 100 gas, consumes the key and new value from the stack, and writes the exact owner/transaction-scope/key endpoint in namespace 12. The context's static-call flag must be zero. It appends the previous value to the undo journal using header kind 12. Header, key and previous-value cells consume a literal-zero triple at one actual previous timestamp and are written together at the opcode clock. The owned head is consumed and advanced by one; its frontier cannot be later than the opcode clock. Integer overflow of clock, PC or journal head is forbidden.

The packed gas/height subtraction checks both field-boundary carry taps. Insufficient gas cannot borrow from stack height, and insufficient height cannot borrow from paid memory extent. The component has 53 primary words and 89 arithmetic image words. Old KV payload, new stack payload and journal payloads are shared expressions; the append allocates no duplicate value registers.

## Warm and cold SLOAD (0x54)

Slot warmth uses namespace 13 in the same KV interface, indexed by owner/transaction-scope/key, independently of the persistent account epoch. A successful warm body receives literal value [1,0,0,0] and charges 100 gas. A successful cold body receives literal zero, charges 2100 gas and writes [1,0,0,0]. It journals the previous zero warmth value using header kind 13, so rollback can restore warmth independently of the persistent value in namespace 11. Both static and ordinary contexts permit this readonly persistent load.

These are two conformations with the same opcode byte. Their literal warmth endpoints determine which can match the actual history. There is no independently guessed or committed warm flag. The warm body has 42 primary / 69 arithmetic image words; the cold body has 48 / 84. Cold journal append uses the same triple/head fragment as TSTORE.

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
| Warm unchanged | 46 | 87 |
| Cold unchanged | 52 | 102 |
| Warm changed | 72 | 132 |
| Cold changed | 75 | 142 |

Changed-body totals exclude the separate helper visit; both visits and their receipt are included in the linked proofs. These are actual word layouts, not estimates from Boolean widths.

The [validation record](../benchmarks/word-chiplets/persistent-store-validation.json) contains one complete pricing-helper proof covering 128 cases and five connected SSTORE/STOP proofs covering all four bodies, including a negative refund delta. It records 1260 gas/height/static/paid-extent boundaries and six rejected incorrect-result, wrong unchanged-history or forged caller-charge cases. A correspondingly altered public halt-gas claim cannot rescue the forged charge. Initial state, original values, refund fields and journal endpoints remain explicit; this is not state-root authentication or fault completeness.

## Remaining integration

The [typed KV providers](Word-DSL-kv-declarations.md) now close persistent,
transient, warmth and original-value histories. Persistent instances span
transactions per owner/epoch; original snapshots read the actual persistent
history at the admitted transaction-start epoch and clock. Their connected
two-transaction fragment retains explicit account/context-switch and
authentication boundaries.

Successful storage bodies still need their completed-next-fault conformations and all dynamic source-fault coverage. Owner/epoch freshness, fresh transaction scopes and ordered transaction-start clocks remain admission obligations. Persistent history is continuous per owner/epoch across transactions; a transaction must not initialize it again merely to reset its local scope. Original-value initialization must capture the actual transaction-start persistent history for the admitted start epoch, even if a later CREATE changes the executing frame’s epoch. Persistent-state authentication, transaction signatures and full execution-block validation remain later integration work.
