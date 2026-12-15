# Concrete CALL-family preparation and entry

## Definition 1. Call preparation

A **call preparation** is the prefix of CALL (`0xf1`), CALLCODE (`0xf2`),
DELEGATECALL (`0xf4`) or STATICCALL (`0xfa`) that authenticates the operand
stack and frame context, expands the caller's memory immediately, and records
its successor. Account resolution and entering the child are separate stages.
The prefix consumes the caller's unique hot-control token and emits one
[prepared call](#definition-3-prepared-call). It emits no child or parent hot
control until a later stage chooses the appropriate transition.

## Definition 2. Arguments and memory

CALL/CALLCODE pop seven full 256-bit words in order: requested gas, target,
amount, input offset, input length, output offset, output length.
DELEGATECALL/STATICCALL pop six, omitting amount and supplying zero there.
The target is truncated to its low 160 bits. Requested gas remains a complete
256-bit value for later forwarding. No amount or requested-gas narrowing is
performed. The last popped output-length slot becomes the zero result slot in
the same inline stack visit, so parent height is `oldHeight−argumentCount+1`.
All active stack words and context field `0x102` are authenticated history
records. There are no stack/memory service calls.

Memory gas is 32 bits, paid words 21 bits, and admitted nonempty byte geometry
26 bits. Empty ranges ignore arbitrary 256-bit offsets and use canonical zero
offsets in [the prepared tuple](#definition-3-prepared-call). For a nonempty
range `(o,n)`, define `r(o,n)=ceil((o+n)/32)`; an empty range has `r=0`.
With `C(w)=3w+floor(w²/512)` and `r=max(r(input),r(output))`, the total exact
charge is `C(max(oldWords,r))−C(oldWords)`. Charging the two expansions in the
reference's output-then-input order gives that same difference by telescoping.
Initial frame gas is strictly less than 2³².

Each argument-count family has three physical conformations:

| Conformation | Accepted prefix |
| --- | --- |
| Within, variant 1 | Stack/context/static checks pass, both ranges fit already-paid memory, and the cached successor is defined. |
| Grow, variant 2 | Those checks pass, actual memory grows, and the cached successor is defined. An ordinary `memory_grow` receipt binds the exact gas and maximum extent. |
| Pessimistic | Preparation fails, or preparation succeeds and the cached successor is undefined. Output/input `memory_quote` receipts bind the full-width classification. |

A normal conformation checks full-word length bounds and checks offset high
bits only for a nonempty range before using its low bits. The grow helper
checks the maximum extent before 21-bit narrowing. Pessimistic preparation
quotes output first, then input only if output succeeded. After an output
failure, the second quote uses the original paid extent and an empty range;
it never feeds an oversized failed quote extent to a 21-bit helper input.
Stack failure and static failure also quote empty ranges with zero gas.
A nonzero CALL amount in a static context fails. CALLCODE follows the project's
reference and has no corresponding static-value prohibition.

## Definition 3. Prepared call

A **prepared call** is the following 33-word flag-28 tuple:

`[28,run,ticket,clock,opcode,parentFrame,parentCode,parentResumePC,gas,parentHeight,parentCodeSize,parentPaidWords,parentDispatch,context0,context1,context2,context3,target0,target1,targetTop32,requested0,requested1,requested2,requested3,amount0,amount1,amount2,amount3,inputOffset,inputLength,outputOffset,outputLength,preFailure]`.

`ticket` is the opcode's incoming clock; `clock=ticket+1`. Context is the exact
256-bit field `0x102`: owner160, transaction generation64, static bit and31
zero high bits. Byte offsets/lengths in the tuple are 26-bit admitted values.
`preFailure` distinguishes an invalid preparation from a valid call whose
successor is undefined. A failed preparation uses gas zero and canonical
empty byte ranges. A successful preparation retains its exact gas and paid
extent.

## Definition 4. Cached successor

A **cached successor** is the authenticated code byte at the incoming PC,
with zero STOP beyond code size. The prefix caches that byte directly as
dispatch and records the following byte's PC. Undefined successors
use the pessimistic conformation and record shared fault dispatch 65536.
A valid call with that successor still resolves and executes the child; only
its later parent resumption enters the fault worker with gas zero. There are
no individual undefined-byte component IDs. A preparation that already fails
performs no successor fetch or PC-carry check and carries canonical fault
continuation; its later abort has no parent resumption.

## Definition 5. Resolved call interface

A **resolved call** is a 43-word flag-29 tuple. Its first33 fields match
[the prepared call](#definition-3-prepared-call), with clock, gas and failure
updated by account resolution. Ten appended fields are raw code handle,
raw code size, native flag, an empty-account touch candidate bit, two zero
limbs, and original target account metadata (four limbs). The intermediate
flag31 still carries the three-limb delegate address in those positions; entry
consumes only the final flag29 interpretation.

Resolution clears parent return descriptor `0x101` and RETURNDATASIZE `0x3d`,
touches/journals account warmth before the child mark, charges exact account
access/value/dead-account gas, and handles at most one delegated-code hop.
A delegate pointing at a precompile selects empty code and native false. An
original precompile target selects native entry before delegation properties,
regardless of that account's raw code. This resolution stage is implemented in
separate parent-owned modules, not by a cryptographic oracle in this prefix.
Source code/property authentication remains an explicit boundary obligation.

## Definition 6. Entry decision and forwarding

An **entry decision** consumes [a resolved call](#definition-5-resolved-call-interface).
The owned packet is the local precondition: preparation and resolution already
establish its opcode, widths, context, gas, flags and original metadata. Entry
does not duplicate their checks. A literal failure/candidate field in its
flag29 receipt binds the selected branch. New authenticated depth, balances,
marker words and allocator/arithmetic constraints are checked here.

Depth is cold field `0x104=[depth,0,0,0]`, with depth between 0 and 1024. The
sender is the original parent context owner. A nonzero amount requires the
sender balance even for self-target CALL/CALLCODE. Define available gas `a`,
requested full word `q`, `cap=a−floor(a/64)`, `forward=min(q,cap)` and stipend
`s=2300` for a nonzero amount, otherwise zero. The comparison first checks the
requested word's high224 bits, then uses 32-bit arithmetic. Parent retained
gas is `a−forward`, child gas is `forward+s`, and its 32-bit carry is excluded.
No large multiplication or division kernel implements this forwarding rule.

`call_entry_abort` consumes resolver failure and emits an exceptional
[halt record](Concrete-frames.md#definition-2-halt-record) with gas/data zero.
`call_entry_soft_failure` consumes nonfailure and authenticates depth1024 or
insufficient balance. It leaves result zero and refunds all forwarded child
gas, giving parent gas `a+s`; carry is excluded. The cached parent dispatch
and PC resume at clock plus one, with gas zero for shared-fault dispatch65536.
No child, allocator, transfer or deletion marker is used on either failure.
The zero result slot and cleared returndata are bound by the earlier stages.

## Definition 7. Child entry

A **child entry** is a successful [entry decision](#definition-6-entry-decision-and-forwarding)
whose resolved code is nonempty or native. The parent is suspended until the
[shared return protocol](Concrete-frames.md#definition-7-parent-resumption)
resumes it. Depth is below1024 and any amount is covered by sender balance.
There are separate plain and actual-transfer conformations: the latter means
exactly CALL, nonzero amount, target different from context owner. Their
predicates are disjoint. CALLCODE/self-target still check sender balance but
use the plain conformation and do not transfer funds.

Flag27 is the global monotone fresh-owner allocator `[27,nextOwner]`, shared
with log buffers. Owner zero is reserved. Entry excludes zero, wraparound and
parent alias, consumes this token inline and emits its successor; there is no
allocator service component. Its global invariant supplies uniqueness across
all runs and every earlier resource allocation. The memory tuple has no run
field, so frame owners cannot be reused across runs.

Entry requests scratch declarations through existing flag5 for child RAM0,
stack3 and cold4. RAM's final size witness has21 bits; the stack's maximum
height witness is at most1024. Cold4's exclusive key limit is `0x113`.
The supplied final clock bounds declaration endpoints. Nine concrete cold4
declaration IDs (anchor and batches1–8) implement the same sorted-key protocol
already used for RAM/stack. Actual keys and final values, not an opaque whole
frame predicate, close each resource's history.

Cold frame fields are call bookkeeping records, independently of EVM gas
warmth in namespace14. At one entry clock, thirteen initially-zero fields
are initialized:

| Key | Initial child value |
| --- | --- |
| `0x30` | storage owner: target for CALL/STATIC, parent owner for CALLCODE/DELEGATE |
| `0x33` | caller: parent owner, or inherited parent caller for DELEGATE |
| `0x34` | amount, or inherited parent value for DELEGATE |
| `0x36` | input byte length |
| `0x3d` | zero RETURNDATASIZE |
| `0x100` | calldata descriptor `[parentFrame,inputOffset,inputLength,0]` |
| `0x101` | zero return descriptor |
| `0x102` | child owner160, same transaction generation64, parent static OR STATICCALL |
| `0x103` | signed refund zero |
| `0x104` | parent depth plus one |
| `0x110` | parent frame, code, code size, cached resume PC |
| `0x111` | retained parent gas, result height, paid words, cached dispatch |
| `0x112` | caller output offset, output limit, journal mark, zero |

Only DELEGATE reads parent caller/value fields, and their actual timestamps
are authenticated separately. The three saved return cells are initialized
and subsequently read together, establishing their common timestamp invariant.
Input bytes borrow the suspended parent's RAM without a copy. Child paid
memory and stack start at zero. Code loading supplies immutable raw code and
properties; non-native entry authenticates and emits its first byte directly
and starts at PC1. The corresponding valid body consumes that byte. An undefined first byte selects shared fault
with gas zero. No component is registered for each undefined byte.

Native entry emits `[30,run,childFrame,clock,target0,target1,targetTop32,gas]`
for the original target. It fetches no code byte. These drivers, cryptographic
extensions and their pricing/completion remain separate integration work.
Delegation resolution has already disabled native entry for a delegated
precompile destination.

## Definition 8. Value transfer and undo records

An **actual value transfer** is [the transfer entry predicate](#definition-7-child-entry).
It subtracts the amount from sender balance and adds it to recipient balance
modulo256, matching the project's Word arithmetic. No extra recipient-overflow
precondition is imposed. Two namespace16/key0 undo entries record the previous
balances. If the original recipient exists bit is zero, one further
namespace16/key2 undo entry records its metadata, then exists becomes one.
Nonce, raw code handle and raw size are preserved. A positive addition can
wrap modulo256 to zero. If nonce and raw code size are also zero, two separate
wrap-touch variants record the resulting empty-account deletion mark; the
ordinary transfer variants reject that case. This imposes no total-supply or
recipient-overflow admission restriction. The absent account's raw
empty-code hash must already be bound by account declaration/loading; entry
does not fabricate or change a hash.

The saved child mark is the shared flag21 head **before** these effects.
New entries follow it, so child failure undoes its transfer while preserving
the caller's earlier account warmth. Existing undo RAM namespaces8/9/10 store
header/key/previous-value at each index, with coupled timestamps. Reused
indices consume their actual previous records; they are not assumed zero.
Head overflow and all active history timestamps are checked. CALLCODE and
self-target CALL do not append these entries.

## Definition 9. Empty-code completion

An **empty-code completion** is a successful entry decision with native false
and resolved code size zero. Two shared variants, plain and transfer, use the
same balance/journal rules above. They authenticate the exact zero result-slot
record written by preparation at `ticket=opcodeClock`, then write one at the
entry clock. No other stage writes that slot while the parent is suspended.
All forwarded gas is unused, so returned parent gas is exactly `a+s`; cached
fault dispatch still supplies zero gas. Returndata stays empty from resolution.

These variants allocate no owner, initialize/declare no child, and emit no
flag25/return/copy continuation. Empty plain needs no journal-head interaction.
Empty transfer appends to the current parent trail, so an ancestor can later
undo it. A delegated-precompile destination resolved to empty code uses this
same completion. Normal child-entry variants require native OR nonempty code,
so they cannot duplicate the empty completion.

## Definition 10. Empty-account deletion markers

An **empty-account touch candidate** is resolver packet field36: CALL or
STATICCALL, amount zero, original exists bit one, and original balance, nonce
and raw code size all zero. The resolver authenticates this condition. Other
final packets have candidate zero; delegated code has nonempty designation
bytes and is not a candidate. Ordinary entry receipts bind candidate zero.
Two rare touched variants handle candidate one, for native child entry and
empty-code completion. This keeps their extra ports out of the common paths.

Namespace22/key2 stores a rollbackable touched-for-empty-deletion bit for the
original address and transaction generation. The rare variants authenticate
its boolean word, set it to one and append undo22 only for a zero-to-one
transition. A real child's saved mark precedes this append. An already-one
marker creates no extra undo record. Abort and soft failure touch neither marker.
This supports transaction-end empty-account deletion, including reverted
execution, as required by [EIP161](https://eips.ethereum.org/EIPS/eip-161).

Namespace22/key3 stores a separate sticky RIPEMD160 touch bit. For original
target address3, touched entry authenticates and sets it without any undo
entry. Other addresses cancel the unused record pair. Transaction entry
initializes this bit to zero. Owned lifecycle appenders emit undo keys0/1/2,
and never key3. Thus both child and ancestor rollback leave this marker set.
This follows the explicit consensus exception in
[Geth's journal marker](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/state/journal.go#L271-L286)
and its
[touch writer](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/state/journal.go#L380-L398).

Finalization deletes an existing account when destroyed-key1 is set, or when
(key2 OR key3) is set and the final account is empty. It must inspect sticky
key3 even after root failure. Root rollback reconstructs initial account
values while retaining this marker; final deletion/root authentication remains
separate work. Positive transfers which wrap an existing recipient to zero are handled
explicitly by the wrap-touch variants. They authenticate the computed zero
balance and original zero nonce/code size, require the existing account bit,
and set key2 with its ordinary undo22 entry. Its prior one value needs no
new append. The third transfer triple is reused for this marker because
that existing recipient needs no E0-to-E1 metadata write.

These positive-value cases never write sticky key3, even at address3. A
positive AddBalance uses an ordinary balance change, unlike a zero-value
empty-account touch; see the pinned [balance update](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/state/state_object.go#L485-L502).
Child rollback therefore restores both balances and key2 without inventing
a sticky deletion effect on an initially-empty ancestor state.
No generic permission or lifecycle service component is added.

## Definition 11. Witness layout

All entered variants use119 physical64-bit input words:

| Words | Meaning |
| --- | --- |
| 0–41 | resolved flag29 fields, excluding its flag |
| 42–43 | parent depth and previous timestamp |
| 44–48 | sender balance256 and previous timestamp |
| 49–53 | inherited caller256 and timestamp |
| 54–58 | inherited value256 and timestamp |
| 59–62 | fresh owner, RAM limit, stack limit, final declaration clock |
| 63–68 | first raw code word256, timestamp, unused former child-dispatch slot |
| 69 | current shared journal head |
| 70–75 | recipient balance256, balance timestamp, metadata timestamp |
| 76–111 | three prior triples of undo words |
| 112–114 | common timestamps of those triples |
| 115–118 | current key2 bit/timestamp, key3 bit/timestamp |

Zero-value touched variants reuse the first prior triple for their one
possible append. Positive-wrap variants reuse the third triple; they retain
the first two account-balance undo entries and have no key3 resource ports.
Unused ports cancel or are omitted, and unused witness inputs impose no domain
assumption. Abort has42 inputs; soft failure adds depth/balance through word48.
The local correctness statement is conditional on the owned well-formed
packet and allocator/resource invariants stated above. General correctness,
resource bounds and root initialization/finalization are not proved here.
CREATE entry and the identity child driver are supplied by separate modules;
the SHA-256/RIPEMD-160 and BLAKE2F drivers are likewise supplied separately.
Native root wrappers and the root-result endpoint are implemented;
authenticated root admission/finalization remain separate.

## Measured concrete costs and checks

`callPrepareWorkers` returns six added workers covering four opcode bytes:

| Family | Within rows / witness words | Grow rows / witness words | Pessimistic rows / witness words |
| --- | ---: | ---: | ---: |
| CALL/CALLCODE | 2995 / 92 | 2971 / 93 | 4395 / 127 |
| DELEGATECALL/STATICCALL | 2659 / 82 | 2635 / 83 | 3994 / 116 |

The value family has10 inline resource/control slots per side; grow adds one
send and pessimistic adds two sends for helper receipts. The plain family has
one fewer stack record. Maximum tuple size is33. Shared helpers add3121 rows
for one normal growth visit or3487 rows for each of the two pessimistic quotes.
Memory growth remains marked for efficiency improvement. Helpers are not
replicated IDs for each opcode.

Lean build, actual Rust matrices and executable witness recipes pass within,
growth, empty ranges with maximum offsets, static CALLCODE value, static CALL
failure, stack failure, oversized output/input and failed output extents beyond
21 bits. A valid call with undefined successor produces preFailure0 and
cached65536 while retaining its actual gas. Normal conformations reject that
successor; pessimistic rejects a wholly successful defined successor.
No proof integration or test theorem/file was added. General frame/opcode
correctness, entry/root linking and resource bounds remain open.


`callEntryWorkers` returns ten shared service IDs:

| Worker | Boolean rows | Witness words | Sends / receives |
| --- | ---: | ---: | ---: |
| Abort | 0 | 41 | 1 / 1 |
| Soft failure | 901 | 62 | 3 / 3 |
| Entered plain | 3485 | 119 | 25 / 21 |
| Entered transfer | 5667 | 198 | 36 / 32 |
| Empty plain | 1197 | 65 | 4 / 4 |
| Empty transfer | 3379 | 145 | 16 / 16 |
| Entered plain touched | 5055 | 159 | 30 / 26 |
| Empty plain touched | 2767 | 106 | 10 / 10 |
| Entered transfer wrap touch | 5665 | 197 | 36 / 32 |
| Empty transfer wrap touch | 3377 | 144 | 16 / 16 |

Maximum tuple size stays43. The separate `callColdDeclarationWorkers` factory
returns nine IDs: anchor0 rows; batches1–8 cost507,767,1027,1287,1547,1807,
2067,2327 rows. These are concrete matrices with executable witness recipes.
They are not duplicated in the ten-worker service factory.

Actual kernel runs cover resolver/entry handoffs, native/delegated routes,
depth and balance soft failure, DELEGATE caller/value inheritance, STATIC,
recipient modulo wrap, reused nonzero undo cells and cached shared fault.
Fresh owner zero/wrap/alias, invalid entered depth and excessive stack limit
are rejected by actual matrix validation. Composed preparation/resolution/
empty-entry/STOP traces close their outer permutation boundary. The undefined
successor case continues the actual call, then rolls back warmth, both balances
and recipient E0-to-E1 metadata through shared frame return to its ancestor.
The native RIPEMD marker run treats the native request/exceptional completion
as an explicit accelerator boundary; it closes the actual surrounding entry,
child/ancestor rollback and cold declarations. Its ordinary key2 returns to
zero while sticky key3 remains one. The [native driver](Concrete-hash-precompiles.md) is now implemented and has
separate complete compression/declaration executions; this earlier lifecycle
execution does not certify that driver. No proof integration or test theorem/file is added.


Positive-wrap executions additionally cover marker zero/one, address3/42,
native entry and empty-code completion. The ordinary transfer bodies reject
wrap-created empty recipients, while nonzero nonce/code cases remain ordinary
modular transfers. New wrap bodies contain no key3 read or write. A linked
execution funds initially-empty E1 address3 through an actual SELFDESTRUCT,
performs two positive-wrap native CALLs, and rolls back both children before
an ancestor rollback undoes the funding. The native failures have an explicit
RIPEMD gas boundary: input500 costs2520, exceeding the forwarded2301/2300.
All actual surrounding kernel/control/resource joins close. Nine actual
nonzero journal cells are reused between calls; all fifteen journal cells
and twenty-six child cold fields close through declaration kernels. The
final ordinary/sticky markers are both zero and the original empty E1
account is retained. This verifies the staged implementation, not the separate
RIPEMD driver refinement, and requires no global balance-supply assumption.
