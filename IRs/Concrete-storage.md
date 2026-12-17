# Concrete storage components

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

The [concrete catalogue](Concrete.md) now has bounded components for TLOAD, TSTORE, SLOAD and SSTORE. A component consumes one execution-control tuple, authenticates its operands and context through explicit history records, charges gas immediately and emits the next execution-control tuple. Storage access and undo append happen inside that component. There is no separate KV read or KV write component.

## Storage context

A storage context is the 256-bit cold-frame value at key 0x102 in memory namespace 4. Its low 160 bits are the storage-owner address, the next 64 bits are the transaction generation and bit 224 is the static flag. Bits 225–255 are zero. The frame constructor must bind this value to the call kind: DELEGATECALL/CALLCODE retain the caller's storage owner; CALL/STATICCALL select the callee's owner. The static flag propagates through child calls. Storage components authenticate the context before using its owner or a static failure.

A KV history record is the existing tuple (1, namespace, owner₀, owner₁, owner₂, generation, key₀, key₁, key₂, key₃, timestamp, value₀, value₁, value₂, value₃). The owner has 160 bits, so owner₂ uses only 32 bits. Keys and values retain the full 256-bit EVM width.

| KV namespace | Value | Initial boundary requirement |
|---|---|---|
| 11 | Current persistent storage word | Bind to the admitted persistent-state value |
| 12 | Transient storage word | Zero for every declared key in a fresh generation |
| 13 | Storage-slot warmth, encoded as the word 0 or 1 | Bind to the admitted transaction access list |
| 15 | Immutable original persistent storage word used by SSTORE | Bind immutably to the transaction-start value |

Namespace 14 stores [account warmth](Concrete-account-opcodes.md#account-warmth). An account-warm sentinel cannot share namespace 13 with arbitrary 256-bit storage-slot keys. Transaction generations must be fresh and shared by the transaction's frames. Final transient and warmth values are discarded when that generation ends. Persistent-state authentication and updated-root production remain separate boundary obligations.

## Transient access

TLOAD replaces its stack key with the authenticated namespace 12 value and charges 100 gas. It is valid in a static context. TSTORE pops key and value, replaces the namespace 12 value and charges 100 gas. It rejects a static context and appends the prior transient value to the [undo trail](#undo-trail). These prices and the static/rollback behavior follow [EIP-1153](https://eips.ethereum.org/EIPS/eip-1153). TSTORE does not inherit SSTORE's 2,300-gas stipulation.

The current TSTORE component appends an undo entry even if the new value equals the prior value. That preserves the effect and gives a simple one-entry resource bound; eliminating same-value appends is an efficiency option. A successful TLOAD uses four resource-history interactions: stack, context, transient KV and code. A successful TSTORE uses eight: two stack, context, transient KV, three journal cells and code. TSTORE additionally consumes and replaces the journal-head token.

## Persistent load and slot warmth

SLOAD has two successful conformations. The warm conformation authenticates warmth word 1, charges 100 gas and reads namespace 11. The cold conformation authenticates warmth word 0, charges 2,100 gas, reads namespace 11, changes warmth to 1 and appends an undo entry with previous warmth 0. The warmth key includes both storage owner and slot. A reverted call must restore the access set to its call-entry state, as specified by [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929).

The warm conformation uses five history interactions: stack, context, current storage, warmth and code. The cold conformation adds three journal-cell interactions and the journal-head token. The current storage value is preserved; the popped stack key is replaced by that value. Both conformations are valid in a static context.

## Persistent store and refund delta

SSTORE authenticates the original word o from namespace 15, current word c from namespace 11, new stack word n and slot warmth. The finite pricing circuit implements the project's [storagePrice schedule](../ZoltraakEVM/ZkEvm/EVM/Data.lean), with the cold surcharge from [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929) and the clear refund from [EIP-3529](https://eips.ethereum.org/EIPS/eip-3529). The warm charge and signed refund change are:

| Condition | Warm charge | Refund change |
|---|---:|---|
| c = n | 100 | 0 |
| c ≠ n, o = c = 0 | 20,000 | 0 |
| c ≠ n, o = c ≠ 0 | 2,900 | 4,800 if n = 0, otherwise 0 |
| c ≠ n, o ≠ c | 100 | Remove 4,800 if o ≠ 0 and c = 0; add 4,800 if o ≠ 0 and n = 0; if n = o, also add 19,900 for o = 0 or 2,800 otherwise |

A cold slot adds 2,100 to the charge. SSTORE rejects a static context and gas ≤ 2,300 before permitting a write. The latter stipulation and signed per-frame refund behavior follow [EIP-2200](https://eips.ethereum.org/EIPS/eip-2200). Refunds do not increase the current remaining gas. Transaction-end refund caps and fee settlement remain outside these message components.

The pricing circuit uses full-width equality/zero predicates, a 15-bit unsigned charge and a signed 16-bit refund delta, sign extended into a 64-bit carrier. The charge is at most 22,100 and the refund delta lies in [−4,800,19,900]. It uses no integer multiplication.

SSTORE has warm and cold successful conformations and one shared pessimistic conformation. A successful changed value replaces namespace 11 and appends its prior value with undo kind 11. A cold slot also appends a kind 13 warmth undo entry before the persistent-value entry. An unchanged current value needs no persistent-value undo entry. Thus the head advances by cold + changed, between zero and two, with overflow checks on active appends. The warm conformation omits the unused cold-entry memory ports entirely. A rollback restores the persistent word before the warmth bit when both were appended.

A frame refund delta is the signed 64-bit integer encoded in the low limb of cold-frame key 0x103. Its other three value limbs are bound to zero directly in the history tuple. SSTORE reads that counter, adds the pricing delta and rejects signed overflow. It initializes to zero on frame entry. Successful return adds the child's delta to the parent's counter; revert discards the child delta. This represents the transaction-wide refund without journaling a separate refund entry. The [CALL-return consumer](Concrete-frames.md#definition-7-parent-resumption) implements successful-return merge and failure discard. Frame producers initialize the counter and [root settlement](Concrete-root-settlement.md) carries its final value. Proving signed-range preservation and the complete composition remains part of refinement.

SSTORE's pessimistic component authenticates context before claiming a static failure, and authenticates key, new value, current/original values and warmth before claiming a dynamic price failure. Failed reads preserve their KV values while advancing authenticated read timestamps. A source failure never changes storage, warmth, refund or the trail head. A successful prefix before an undefined following byte performs the updates and enters shared fault; frame unwinding then rolls back the journal and discards the frame refund delta.

## Undo trail

The journal head is the token (21, run, frontier, top). Every head receiver checks frontier ≤ its authenticated opcode clock and emits the next clock even when top is unchanged; see the [exact frontier ABI](Concrete-journal-frontier.md). Its owned channel includes every 64-bit top value a component can emit. An append at top j consumes zero-valued records for journal namespaces 8, 9 and 10, all owned by run at key j, at their actual previous timestamp. It replaces them with the undo header, slot key and prior KV value, advances their timestamp to the opcode clock and emits head j + 1. An active append checks counter overflow. Rollback clears popped triples at the rollback clock; the [zero-tail invariant](Concrete-journal-zero.md#zero-tail-invariant) therefore permits reuse with literal-zero values while retaining genuine, potentially nonzero timestamps. The legacy journal-value input slots are reserved and ignored.

The undo header is the existing [rollback-component](../ZoltraakEVM/ZkEvm/Circuit/Journal.lean) encoding: 160-bit owner, 32-bit namespace, 64-bit generation. TSTORE records namespace 12 and the prior transient value. A cold SLOAD/SSTORE records namespace 13 and prior value zero. A changed SSTORE records namespace 11 and its prior persistent value. The existing rollback visit restores these namespaces while preserving monotone resource timestamps.

The frame manager initializes the head, saves its mark on child entry and preserves the shared head on successful return. To roll back a child, it consumes the current head into the existing channel flag 9 rollback cursor. After channel flag 8 reports the saved mark, it restores channel flag 21 with that mark and the actual rollback completion clock before resuming the caller. The [CALL-return components](Concrete-frames.md#definition-7-parent-resumption) now implement this head/rollback bridge. Frame entry must still establish the saved mark and suspended-child token.

### Coupled journal declarations

An undo entry's three cells use one common timestamp. They begin at timestamp zero. Every append visits all three at one clock; every rollback visit clears and advances all three at one clock. Under those owned writers, equality of their timestamps is an inductive invariant. No other component may access namespaces 8–10 outside that coupled protocol. The existing generic rollback signature has three timestamp fields; on a compatible journal history their values coincide.

The declaration cursor is (23, run, preceding key plus one, limit, final clock). Its demand is (24, run, limit, final clock). A declaration batch handles one through eight strictly increasing keys below limit. For each key it sends three zero-valued initial records and receives three independently supplied final values at one common timestamp bounded by final clock. One anchor closes the cursor chain. These nine components avoid twenty-seven namespace-by-namespace declaration variants and check key order only once per journal index. They permit sparse unused keys; every actual journal visit must still close against a declaration.

## Exceptional transitions

There is one pessimistic component for each opcode byte. It accepts a checked source failure, or it performs the operation and authenticates an undefined following byte. It emits the existing shared-fault dispatch label 65536 with zero remaining gas. No new fault-byte component is added.

A basic stack/gas failure permits inactive data reads. TSTORE with otherwise sufficient gas authenticates its context before claiming a static failure, while its operands, transient KV and undo cells remain inactive. For a dynamic SLOAD price failure, the component first authenticates context, stack key and warmth. Otherwise a witness could invent a cold slot to manufacture an exception. It reads current persistent storage only if the price is affordable. A cold warmth read made solely to justify failure preserves the value; no undo entry is appended. Inactive records cancel as identical send/receive pairs.

Source-failure components preserve stack height and PC. A completed prefix before an undefined next byte keeps the operation's effects and enters the shared fault path, whose frame unwinding restores its journaled values. The [CALL-return consumer](Concrete-frames.md#definition-7-parent-resumption) implements that unwind; CALL/CREATE entry and return are implemented; root initialization and finalization remain open.

## Measured components

All counts below are actual matrix rows from the components-only export. There are ten opcode components for four opcode bytes, nine declaration components and one pure pricing helper, for twenty added physical IDs. Resource tuples use at most 15 words; the pure pricing receipt uses 17 words; the existing catalogue's larger crypto tuple still determines its global width.

| Component | Boolean rows | Witness words |
|---|---:|---:|
| TLOAD successful | 998 | 43 |
| TLOAD pessimistic | 1,625 | 53 |
| TSTORE successful | 1,202 | 65 |
| TSTORE pessimistic | 2,792 | 90 |
| SLOAD warm | 1,063 | 45 |
| SLOAD cold | 1,220 | 62 |
| SLOAD pessimistic | 2,874 | 87 |
| SSTORE warm | 4,226 | 121 |
| SSTORE cold | 4,419 | 137 |
| SSTORE pessimistic | 6,018 | 161 |
| Pure storage pricing | 1,649 | 38 |
| Journal declaration anchor | 0 | 4 |
| Journal declaration, one key | 257 | 22 |
| Journal declaration, eight keys | 2,056 | 148 |

The pessimistic components share their rare paths and pay for conditional resource updates there. Successful storage-value movements are affine wiring. Journal declaration batches carry three final 256-bit values per key; their row count comes from scalar order and timestamp conditions, not a whole-store acceptance predicate.

## Refinement and composition boundary

The intended storage theorem states that a linked valid execution from a declared KV map implements the specified key lookup/update, immediate gas change and undo entry, and that rolling back to a saved journal mark restores every affected namespace 11/12/13 value. The pricing theorem states that the finite charge/refund pair equals EVM.storagePrice plus the cold surcharge, and that checked signed-counter addition implements integer addition on reachable counters. The coupled-timestamp theorem states that all three journal-cell timestamps remain equal under the owned writers. These are statements for the later refinement phase.

These local components assume correctly initialized context, transaction
generation, warmth, refund counter and journal endpoints. The implemented
[frame protocols](Concrete-frames.md), [root admission](Concrete-root-admission.md),
[auxiliary declarations](Concrete-root-auxiliary.md),
[storage authentication](Concrete-trie-storage-traversal.md) and
[root settlement](Concrete-root-settlement.md) supply the enclosing interfaces.
Their general composition and EVM refinement proofs remain deferred until
efficiency review.
