# Concrete storage workers

The [concrete catalogue](Concrete.md) now has bounded workers for TLOAD, TSTORE and SLOAD. A worker consumes one execution-control tuple, authenticates its operands and context through explicit history records, charges gas immediately and emits the next execution-control tuple. Storage access and undo append happen inside that worker. There is no separate KV read or KV write component.

## Storage context

A storage context is the 256-bit cold-frame value at key 0x102 in memory namespace 4. Its low 160 bits are the storage-owner address, the next 64 bits are the transaction generation and bit 224 is the static flag. Bits 225–255 are zero. The frame constructor must bind this value to the call kind: DELEGATECALL/CALLCODE retain the caller's storage owner; CALL/STATICCALL select the callee's owner. The static flag propagates through child calls. Storage workers authenticate the context before using its owner or a static failure.

A KV history record is the existing tuple (1, namespace, owner₀, owner₁, owner₂, generation, key₀, key₁, key₂, key₃, timestamp, value₀, value₁, value₂, value₃). The owner has 160 bits, so owner₂ uses only 32 bits. Keys and values retain the full 256-bit EVM width.

| KV namespace | Value | Initial boundary requirement |
|---|---|---|
| 11 | Current persistent storage word | Bind to the admitted persistent-state value |
| 12 | Transient storage word | Zero for every declared key in a fresh generation |
| 13 | Storage-slot warmth, encoded as the word 0 or 1 | Bind to the admitted transaction access list |
| 15 | Original persistent storage word, reserved for SSTORE | Bind immutably to the transaction-start value |

Namespace 14 remains available for account warmth. An account-warm sentinel cannot share namespace 13 with arbitrary 256-bit storage-slot keys. Transaction generations must be fresh and shared by the transaction's frames. Final transient and warmth values are discarded when that generation ends. Persistent-state authentication and updated-root production remain separate boundary obligations.

## Transient access

TLOAD replaces its stack key with the authenticated namespace-12 value and charges 100 gas. It is valid in a static context. TSTORE pops key and value, replaces the namespace-12 value and charges 100 gas. It rejects a static context and appends the prior transient value to the [undo trail](#undo-trail). These prices and the static/rollback behavior follow [EIP-1153](https://eips.ethereum.org/EIPS/eip-1153). TSTORE does not inherit SSTORE's 2,300-gas stipulation.

The current TSTORE worker appends an undo entry even if the new value equals the prior value. That preserves the effect and gives a simple one-entry resource bound; eliminating same-value appends is an efficiency option. A successful TLOAD uses four resource-history interactions: stack, context, transient KV and code. A successful TSTORE uses eight: two stack, context, transient KV, three journal cells and code. TSTORE additionally consumes and replaces the journal-head token.

## Persistent load and slot warmth

SLOAD has two successful conformations. The warm conformation authenticates warmth word 1, charges 100 gas and reads namespace 11. The cold conformation authenticates warmth word 0, charges 2,100 gas, reads namespace 11, changes warmth to 1 and appends an undo entry with previous warmth 0. The warmth key includes both storage owner and slot. A reverted call must restore the access set to its call-entry state, as specified by [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929).

The warm conformation uses five history interactions: stack, context, current storage, warmth and code. The cold conformation adds three journal-cell interactions and the journal-head token. The current storage value is preserved; the popped stack key is replaced by that value. Both conformations are valid in a static context.

## Undo trail

The journal head is the token (21, run, top). Its owned channel includes every 64-bit top value a worker can emit. An append at top j consumes the actual prior records for journal namespaces 8, 9 and 10, all owned by run at key j. It replaces them with the undo header, slot key and prior value, advances their timestamp to the opcode clock and emits head j + 1. An active append checks counter overflow. A rolled-back index may be reused, but its old records and timestamps are read rather than assumed zero.

The undo header is the existing [rollback-worker](../ZoltraakEVM/ZkEvm/Circuit/Journal.lean) encoding: owner160, namespace32, generation64. TSTORE records namespace 12 and the prior transient value. A cold SLOAD records namespace 13 and prior value zero. The existing rollback visit restores these namespaces while preserving monotone resource timestamps.

The frame manager initializes the head, saves its mark on child entry and preserves the shared head on successful return. To roll back a child, it consumes the current head into the existing flag-9 rollback cursor. After flag 8 reports the saved mark, it restores flag 21 at that mark before resuming the caller. These frame-entry/return workers remain an integration obligation.

### Coupled journal declarations

An undo entry's three cells use one common timestamp. They begin at timestamp zero. Every append visits all three at one clock; every existing rollback visit also advances all three at one clock. Under those owned writers, equality of their timestamps is an inductive invariant. No other worker may access namespaces 8–10 outside that coupled protocol. The existing generic rollback signature has three timestamp fields; on a compatible journal history their values coincide.

The declaration cursor is (23, run, preceding key plus one, limit, final clock). Its demand is (24, run, limit, final clock). A declaration batch handles one through eight strictly increasing keys below limit. For each key it sends three zero-valued initial records and receives three independently supplied final values at one common timestamp bounded by final clock. One anchor closes the cursor chain. These nine components replace twenty-seven namespace-by-namespace declaration variants and check key order only once per journal index. They permit sparse unused keys; every actual journal visit must still close against a declaration.

## Exceptional transitions

There is one pessimistic worker for each opcode byte. It accepts a checked source failure, or it performs the operation and authenticates an undefined following byte. It emits the existing shared-fault dispatch label 65536 with zero remaining gas. No new fault-byte component is added.

A basic stack/gas failure permits inactive data reads. TSTORE with otherwise sufficient gas authenticates its context before claiming a static failure, while its operands, transient KV and undo cells remain inactive. For a dynamic SLOAD price failure, the worker first authenticates context, stack key and warmth. Otherwise a witness could invent a cold slot to manufacture an exception. It reads current persistent storage only if the price is affordable. A cold warmth read made solely to justify failure preserves the value; no undo entry is appended. Inactive records cancel as identical send/receive pairs.

Source-failure workers preserve stack height and PC. A completed prefix before an undefined next byte keeps the operation's effects and enters the shared fault path, whose frame unwinding restores its journaled values. The final frame-unwind consumer remains open.

## Measured components

All counts below are actual matrix rows from the workers-only export. There are seven opcode components for three opcode bytes and nine declaration components, for sixteen added physical IDs. The longest tuple is 15 words; the existing catalogue's larger crypto tuple still determines its global width.

| Component | Boolean rows | Witness words |
|---|---:|---:|
| TLOAD successful | 998 | 43 |
| TLOAD pessimistic | 1,625 | 53 |
| TSTORE successful | 1,202 | 65 |
| TSTORE pessimistic | 2,792 | 90 |
| SLOAD warm | 1,063 | 45 |
| SLOAD cold | 1,220 | 62 |
| SLOAD pessimistic | 2,874 | 87 |
| Journal declaration anchor | 0 | 4 |
| Journal declaration, one key | 257 | 22 |
| Journal declaration, eight keys | 2,056 | 148 |

The pessimistic workers share their rare paths and pay for conditional resource updates there. Successful storage-value movements are affine wiring. Journal declaration batches carry three final 256-bit values per key; their row count comes from scalar order and timestamp conditions, not a whole-store acceptance predicate.

## Refinement and remaining work

The intended storage theorem states that a linked valid execution from a declared KV map implements the specified key lookup/update, immediate gas change and undo entry, and that rolling back to a saved journal mark restores every affected namespace-11/12/13 value. The coupled-timestamp theorem states that all three journal-cell timestamps remain equal under the owned writers. These statements are requirements for later refinement; no new proof or example/test theorem is claimed here.

Frame context initialization, unique transaction generations, head and declaration demands, persistent-state authentication/writeback, access-list initialization and frame rollback/return composition must be linked. The current implementations are resource kernels rather than a complete EVM entry point. SSTORE's original/current/new pricing and signed refund accumulation remain to be connected next. Proof integration stays deferred until efficiency review.
