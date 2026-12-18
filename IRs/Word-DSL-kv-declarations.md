# Typed KV initialization and finalization

## Level and resource identities

This is a direct word-DSL source family. It initializes and closes the KV
histories used inline by storage opcode and rollback components. It adds
no independent read or write service. An EVM key and value each retain four
little-endian 64-bit limbs; an owner retains all 160 address bits.

Current accounts, account warmth and lifecycle markers have separate
[fixed-key profile providers](Word-DSL-account-declarations.md); they do
not pay for the arbitrary storage-key sorting described here.

The [storage context](Word-DSL-storage.md#definition-2-storage-context)
distinguishes a full 64-bit persistent account epoch from a fresh 31-bit
transaction scope. These are different resource identities:

| Kind | Resource | Identity beyond the owner and full key |
| --- | --- | --- |
| 11 | Current persistent value | Account epoch, continuous across transactions |
| 12 | Transient value | Transaction scope |
| 13 | Slot warmth | Transaction scope |
| 15 | Immutable original value | Transaction scope |

A history endpoint is
`[1, kind, owner_low, owner_middle, owner_high, resource_scope, key0, key1, key2, key3, timestamp, value0, value1, value2, value3]`.
Below, H_kind(owner, scope, key, time) = value denotes ownership of that
exact endpoint. The run identifier belongs to declaration authorization
and is absent from the history endpoint itself.

## Authorized declaration scope

Declaration demand 111 has ten words. Its final word has a typed meaning:

| Kind | Exact demand suffix after owner | Final word meaning |
| --- | --- | --- |
| 11 | `[persistent_epoch, initial_clock, final_clock, initialization_mode]` | Persistent initialization: 0 is fact-backed, 1 is fresh zero |
| 12/13 | `[transaction_scope, initial_clock, final_clock, 0]` | Literal zero |
| 15 | `[transaction_scope, initial_clock, final_clock, transaction_start_epoch]` | Actual account epoch at transaction start |

The prefix is `[111, kind, run, owner_low, owner_middle, owner_high]`.
Persistent mode is a literal per source family, not a private flag or a
new primary word. Mode-zero tuples remain identical to the earlier provider.
Lean exposes separate `persistentDemand`/`persistentCursor` and
`originalDemand`/`originalCursor` constructors, so the snapshot epoch cannot
be mistaken for the persistent initialization mode.

For kind 11, resource scope is the persistent epoch and initial clock is
the beginning of that persistent instance's admitted history. Its one
initializer spans the combined block, including every transaction that
uses that instance. A new transaction must not initialize it again.

For kinds 12/13/15, resource scope is the transaction scope and initial
clock is the authorized transaction-start clock. Kind 15 additionally
binds transaction-start epoch to the owner's account epoch at transaction start.
It must not substitute the epoch of a later executing frame. The provider
contains no hardcoded account metadata key or account-field packing.

The anchor checks owner high ≤ 2^32 − 1 and initial clock ≤ final clock.
Transaction scopes must be below 2^31; kind-15 start clocks must be
positive. The anchor consumes one demand and the final declaration cursor,
and emits the initial cursor.

## Sorted full-key cursor

The internal cursor is the corresponding demand payload with channel 112,
followed by seen and four previous-key limbs. Seen is zero with a literal
zero key at the initial cursor. A one-row or sixteen-row batch compares
full unsigned 256-bit keys. Its first comparison is required only when
seen is nonzero; every later key strictly exceeds its predecessor. The
outgoing cursor has seen one and the actual last key.

No key is incremented. Therefore the all-ones 256-bit key is supported.
Each row checks initial clock ≤ actual final timestamp ≤ final clock.
The owner and every scope/clock field are preserved exactly in the cursor.
Owner and transaction-scope ranges are checked by the unique anchor;
batches do not pay for redundant range assertions on these same fields.

With one authorized anchor and no foreign channel-112 writers, a closed
cursor stream has strictly increasing, nonrepeating keys. A nonempty private
cursor cycle would require a strict increase around the cycle, so it cannot
replace the authorized initialization. Root admission must not supply extra
external channel-112 endpoints.

## Fact-backed persistent initialization

A persistent row consumes the exact admitted fact
`[101, 3, 11, run, owner_low, owner_middle, owner_high, epoch, key0, key1, key2, key3, initial0, initial1, initial2, initial3, final0, final1, final2, final3]`.
It emits H_11(owner, epoch, key, initial_clock) = initial value and consumes
the actual final H_11 endpoint with the admitted final value. The final
timestamp lies in the authorized interval.

These initial/final word facts are explicit experimental authentication
boundaries. The helper does not verify a state root or a hash predicate.
Later state admission must supply the applicable actual state values.
A zero initial word alone does not prove account creation. New epochs
require a fresh monotone allocator that is not rolled back and an authorized
creation/reset producer. A restored header's epoch plus one is not a fresh
allocator. No such producer is established by a fact-backed row.

## Conditional fresh-zero persistent initialization

The fresh-zero family has mode 1 in its demand and cursor. Its anchor
consumes an owned mode-1 demand and the final sorted cursor, then emits the
initial cursor. Batches of one or sixteen keys emit
H_11(owner, epoch, key, initial_clock) = 0 and consume actual private final
histories within the admitted clock interval. They accept no initial-value
advice, final-value fact or per-key authentication fact. Their key order,
owner/epoch identity and timestamp rules are the same as the fact-backed
family. Final values may differ from zero after actual clients write them.

The provider consumes fresh-epoch authority; it never produces that
authority. A real creation/reset transition must allocate the epoch from
the owned nonrollback stream and emit the exact mode-1 demand. Its initial
clock is the actual reset clock, and its final clock spans the epoch's
remaining combined-block lifetime. Initializer uniqueness is global per
owner/epoch, including across run labels. An ordinary caller's list of
zero words, a delete bit or `old_epoch + 1` cannot authorize this demand.

The current checkpoint proves only this conditional provider. No allocator,
CREATE, transaction-settlement or reset producer is added. Lifecycle
providers emit no new cleanup jobs. The proposed
[settlement control chain](Word-DSL-transaction-settlement-plan.md) remains
separate work. Active-world storage-root authentication must later bind
the actual active epoch; closing an orphan epoch's histories does not make
it the account's active trie.

## Original snapshot from actual persistent history

Let T be the authorized transaction-start clock, e its admitted start
epoch, and s the fresh transaction scope. A snapshot row consumes
H_11(owner, e, key, previous_time) = v with previous time < T, and emits
H_11(owner, e, key, T) = v. It also emits H_15(owner, s, key, T) = v and
consumes the final H_15 endpoint with exactly the same v. Its final time
lies between T and final clock.

All four messages reuse one four-word snapshot value. There is no separate
initial-original fact or independently supplied final-original vector.
Matching the actual persistent timeline establishes the snapshot value;
valid readonly kind-15 clients preserve it. Admission must establish that
T and e describe the actual transaction-start account. Later epoch changes
affect current persistent histories but do not change this snapshot.

## Transient and warmth histories

A transient row emits H_12(owner, transaction_scope, key, initial_clock) = 0
and consumes its actual private final value. The next fresh transaction
scope starts at zero independently. No transient final-value fact is
required, because this state is discarded at the transaction boundary.

A warmth row consumes
`[101, 3, 13, run, owner_low, owner_middle, owner_high, transaction_scope, key0, key1, key2, key3, initial_warm]`.
Initial warmth is exactly membership in the complete admitted initial
access set. Both true and false facts for declared keys are derived from
that set; omission of a positive membership cannot authorize a cold bit.
Both the initial and private final warmth values are canonical whole-word
bits, with literal-zero upper value limbs. Rollback can restore warmth, so
the provider does not impose an unconditional monotonicity rule.

## Admission helper and composition obligations

`dsl::word::kv::from_admitted` takes persistent-instance boundaries and
transaction boundaries. It derives exact facts/demands, sorts keys in
numeric 256-bit order and returns scope metadata for constructing batches.
It accepts no separate original snapshot value or transient final value.
It emits only fact-backed persistent mode zero, even when all admitted
initial values happen to be zero. It accepts no fresh-zero scope list or
allocation/delete bit. Its returned `ScopeView.parameter` is a typed
`DeclarationParameter`: persistent initialization mode, actual
transaction-start epoch, or transaction-local zero. The genuinely named
`OriginalSelection.transaction_start_epoch` remains unchanged.

Supply all instances and transactions in the combined proof together.
Initializer uniqueness is checked per kind/owner/resource scope across
all runs, since run is absent from histories. Transaction labels are fresh
across the supplied transactions. Their clocks are ordered and their
authorized intervals do not overlap in their interiors. Original selections
must reference declared persistent keys in a continuous instance spanning
the transaction's clock interval.

Admission still authenticates persistent values, the complete initial
access set, transaction-start owner epochs and actual transaction/control
clock ordering. The linked program must contain valid KV writers and only
readonly original clients. Sorted endpoints alone prove neither these
client disciplines nor account-epoch allocation. Transaction signatures,
state-root authentication and full-block admission remain separate work.

## Fifteen source bodies and compiled sizes

`KvDeclarations.components` contains the four earlier families followed
by fresh-zero persistent anchor and one/sixteen-row batches. The table counts actual u64 primary
carriers and arithmetic images. Linked image totals also include two
compressed permutation words per resource tuple.

| Family | Anchor primary/images | Batch one primary/images | Batch sixteen primary/images |
| --- | ---: | ---: | ---: |
| Persistent, fact-backed mode 0 | 13 / 8 | 32 / 36 | 332 / 576 |
| Persistent, fresh-zero mode 1 | 13 / 8 | 28 / 36 | 268 / 576 |
| Transient | 13 / 11 | 28 / 36 | 268 / 576 |
| Warmth | 13 / 11 | 26 / 42 | 236 / 672 |
| Original snapshot | 15 / 16 | 31 / 41 | 301 / 656 |

The accompanying CSV records full linked image counts and chiplet families.
Key comparison uses four word additions and a canonical comparison flag;
it does not materialize a global Boolean representation of the keys.
These static counts are not a benchmark or a speedup claim.

## Earlier connected validation

All twelve bodies pass Lean checking/export and are visited in one complete
91,608-byte WHIR proof. It connects two transactions, two persistent epochs,
six actual storage opcode visits and six closed journal rows. Seventeen-key
selections exercise both batch sizes and include zero, mixed-limb ordering
and the maximum 256-bit key.

The first original snapshot reads value 7 from the actual initial persistent
history. An explicit epoch-switch boundary changes current persistent scope
while transient, warmth and original histories remain in the first
transaction scope. The second transaction captures value 11 from the actual
updated persistent history, uses a new original/warmth/transient scope and
reads zero from the fresh transient state. Persistent initialization occurs
only once per owner/epoch across both transactions.

Twelve admission controls and twenty-two native bounds/order/warmth controls
reject. Six fresh forged-state proofs reject altered snapshot data, an
unauthorized later snapshot clock or start epoch, incorrect admitted warmth
membership, a wrong persistent final-value fact and missing initialization
authority. No KV, declaration cursor or journal history endpoint remains
external in the positive fragment.

The frame/context-switch, stack, code, control, refund and admitted-state
boundaries remain explicit. This is executable protocol validation; it does
not establish a CREATE producer, state-root/transaction authentication,
full-block execution or a formal Lean equivalence theorem.

## Conditional fresh-zero validation

All fifteen bodies pass Lean checking/export. The twelve earlier source
JSON records are exactly identical to the retained pre-extension export.
The three new bodies are all exercised over seventeen sorted keys, including
zero, a mixed-limb key and the maximum 256-bit key. An original-snapshot
provider reads the actual zero persistent history at its authorized start
clock, and an explicit fixture write changes one persistent value later.
All persistent/original history endpoints are internal.

Two complete WHIR proofs accept, with the same conditional authority and
different private final values: 68,280 and 68,984 bytes. The boundary owns
one mode-1 demand and one original-snapshot demand. It does not pretend
to produce either allocation/reset authority or transaction admission.
The fixture write is a direct owned history transition, not an SSTORE,
CREATE or account-settlement implementation.

Seven freshly generated false proofs reject missing demand, mode-zero
substitution, wrong epoch, fabricated previous value, fabricated original
snapshot, a final value inconsistent with the write, and a repeated anchor
using one authority. Six owner/clock/key-order guards reject. Ordinary
fact-backed admission still emits mode zero. Source inspection verifies
that no new body sends demand 111, consumes fact 101, or accepts an initial
value vector.

The new primary layouts omit four initial-value carriers per row, and
their linked layouts omit the per-key fact tuple. This is a concrete
layout difference, not a proving-time claim or evidence for the missing
freshness/reset control chain.
