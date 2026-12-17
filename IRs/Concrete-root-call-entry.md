# Root CALL resolution, effects and launch

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

## Definition 1. Admitted message

This family continues the clean [message admission](Concrete-root-admission.md#definition-1-scope-and-prelude).
StateRootBefore is after the transaction prelude and before message effects.
The prelude authenticates nonce/authorization changes, initial access warmth,
immutable input and environment. Root execution has depth 0 and static=false.
The gas in message authorization (channel flag 89) is the full admitted execution gas, below 2³².
These components charge no CALL-opcode access/value/new-account fee, do not
apply the 63/64 forwarding cap, and add no stipend. They do not implement
transaction validation, fee accounting or public root acceptance.

A component consists of its finite matrix and resource ports; a visit is
one instance of that component. The family has twelve components: two
resolution components, five effect components and five frame/launch
components. The two CREATE frame/launch paths are shared with the
[CREATE entry family](Concrete-root-creation-entry.md).

## Definition 2. Entry work (channel flag 91)

The exact 28-word packet is

`[91, stage, run, generation, frame, clock, kind, caller[3], target[3], value[4], gas,`
`inputOwner,inputOffset,inputSize,codeAddress3,codeHandle,codeSize,`
`originalNative,emptyTouchCandidate]`.

Physical inputs 0…26 are this payload without 91. Thus clock is input 4,
run 1, generation 2, frame 3, caller 6…8, target 9…11, value 12…15, gas 16,
input view 17…19, code address 20…22, handle 23, size 24, native 25 and touch 26.
Addresses are 160-bit numeric values in three low-first limbs; EVM words
use four low-first limbs. Admission and exact 91 matching establish the
field domains. No discarded private field can reappear in an outgoing
packet: literal kind/value and self-alias fields are reconstructed on
both sides.

Stages 0/1/2 mean original resolution/delegated resolution/message effects;
7/8 mean fresh-frame initialization/launch. These are linear owned
continuations, not private permission bits. Every continuation is consumed
once. Original code selection fields are zero at stage 0.

## Definition 3. Original and delegated resolution

`root_call_resolve` has 43 scalar inputs: the 27-word payload, target
metadata `[nonce, handle, size, exists]` at 27…30, balance 31…34, immutable
code properties 35…38 and four prior timestamps 39…42 for metadata,
balance, properties and warmth. It advances clock once and preserves gas.

The original target is native exactly for addresses 1…17 or 256. Native
selection has priority over stored code. Otherwise only a 23-byte image
requires a properties read: namespace 7/key 0 records the genuine scanner's
7702 designation target and marker. A designation performs one hop; there
is no recursive designation lookup. An original native target launches its
native implementation. A designation to a native address selects empty
code, as required by the frozen 7702 profile, and does not invoke that native.

Metadata and prelude warmth 14=1 are always authenticated. Balance is read
only for zero value and existing nonce 0/size 0 metadata, to distinguish an
empty account. Properties are read only for nonnative size 23. Inactive
resource pairs have identical timestamps and values and cancel exactly.
Active reads require previous timestamp < clock; values remain unchanged.

`root_call_resolve_delegate` has 33 inputs: payload 27, selected metadata 4
and metadata/warmth timestamps 2. It authenticates destination warmth 1,
reads metadata only for a nonnative destination, advances clock once and
selects actual code handle/size. No new access fee or warm journal belongs
after the prelude checkpoint.

The owned empty-touch candidate is true for a zero-value existing empty
account or a zero-value absent original native target. An absent ordinary
zero-value CALL does not materialize its target.

## Definition 4. First message effects

Resolution and catalogue loading are read-only. The effect prefix therefore
owns literal journal head 0 and unused zero cells in namespaces 8/9/10.
The root admission journal declaration includes every later used index,
including entries subsequently undone. Lifecycle touched/sticky entries
are initially 0 at this clean transaction boundary; nonce/authorization and
warm-set prelude changes are outside the message journal.

The five components are:

| Component | Inputs | Effect |
| --- | ---: | --- |
| `root_call_zero_plain` | 27 | V=0, no owned touch candidate; no account write or clock tick |
| `root_call_zero_touch` | 33 | metadata 4 and stamp; materialize an absent native E, journal T, set sticky R only at address 3 |
| `root_call_value_distinct` | 43 | sender balance 4, recipient balance 4, recipient metadata 4, three stamps; debit/credit and materialize E when absent |
| `root_call_value_wrap_touch` | 43 | same layout; a positive modulo 2²⁵⁶ recipient balance wraps to 0 with nonce/size 0 and E1, so journal T |
| `root_call_value_self` | 32 | balance 4 and stamp; authenticate funding, preserve the same account |

Every positive case requires V>0 and actual sender balance ≥ V. Distinct
and self cases bind actual address inequality/equality. Positive credits
are modulo 2²⁵⁶ without a total-supply admission assumption. The ordinary
distinct case rejects the wrap-empty case. Positive AddBalance never sets
sticky R, including address 3. Zero-value TouchBalance at address 3 does set
R, and R has no undo entry.

Distinct transfers journal sender/recipient balances at 0/1. At 2 they
journal either absent metadata or wrap-empty T; an inactive third entry
cancels exactly. Zero touches journal optional absent metadata at 0, then T
at index 1 if metadata changed or 0 otherwise. Every undo entry stores the
actual owner/generation/namespace, key and old value in one coupled
8/9/10 record. Clock advances once for timed effects. Self transfer has no
journal entry and cannot manufacture duplicate writes to the same cell.

## Definition 5. Fresh frame

`root_frame_call` and `root_frame_create` each take the 27-word payload and
advance clock once. Their scratch 4 inputs are actual fresh zero histories,
closed by admission's declaration demand, not new initialization hints.

| Cold key | CALL | CREATE |
| --- | --- | --- |
| 30 ADDRESS | 160-bit target | 160-bit target |
| 33 CALLER | caller 160 | caller 160 |
| 34 CALLVALUE | 256-bit value | 256-bit value |
| 36 CALLDATASIZE | inputSize 64 | default 0 |
| 3d RETURNDATASIZE | default 0 | default 0 |
| 100 calldata descriptor | `[owner, offset, size, 2]` | default 0 |
| 101 returndata descriptor | default 0 | default 0 |
| 102 execution context | 160-bit target + 64-bit generation, static 0 | same |
| 103 refund | message-local default 0 | default 0 |
| 104 depth | default 0 | default 0 |

Default fields use their genuine fresh scratch zeros without redundant
writes. CALL emits root token `[72, run, frame]`. CREATE emits only
`[92, run, generation, frame, target[3]]`; it never emits 72. Constructor deployment
owns execution result (channel flag 71) directly and cannot use an unchecked raw halt through the
ordinary root adapter. There is no synthetic parent or child-kind 25 token.

## Definition 6. Launch

`root_launch_empty` takes 27 inputs, binds K=S=native=0, and emits actual
success halt 16 at unchanged clock/full gas. `root_launch_native` takes 27,
binds CALL/native 1/K=S 0, and emits actual 30 for the original target, using
the full gas and immutable calldata descriptor. `root_launch_code` takes 32:
payload 27, actual raw ROM word 4 and prior timestamp. It requires size>0,
reads ROM namespace 5/handle/index 0, advances clock, and emits the actual
fetched opcode byte at PC 1 with height 0/paid-memory 0. Undefined bytes use
shared fault 65536 with gas 0. There is no guessed conformation tag.

## Definition 7. Refinement and remaining boundary

The intended unproved refinement composes authenticated resolution,
message effects, initialized frame execution and root settlement. Failure
runs actual journal undo to 0, restoring value/materialization/T while
preserving nonjournaled R. Account clearing therefore uses postrollback
raw endpoints, and prelude sender nonce/authorization/warm effects survive.

This family does not itself authenticate StateRootBefore/After, immutable
input bytes/environment, historical data or output/log public claims.
Those owned admission resources, code catalogue/manifests, actual scratch
and journal declaration closures, account/storage terminals and settlement
must all be linked. Initial code-catalogue 40 joins dominate execution clock;
Code 40 is consumed once, never substituted by a later constructor result.

## Definition 8. Measured concrete cost

These are actual compiled sparse matrices, before any baseline Boolean
proof connection. Pure/native callees and repeated execution visits are
separate from this catalogue cost. All entry packets fit 28 words; the
existing library native receipt maximum remains 52.

| Component | Witness words | Boolean rows | Boolean terms | Send/receive |
| --- | ---: | ---: | ---: | ---: |
| `root_call_resolve` | 60 | 1620 | 7053 | 5/5 |
| `root_call_resolve_delegate` | 37 | 556 | 2616 | 3/3 |
| `root_call_zero_plain` | 20 | 0 | 0 | 1/1 |
| `root_call_zero_touch` | 41 | 992 | 3996 | 11/11 |
| `root_call_value_distinct` | 74 | 2211 | 11509 | 14/14 |
| `root_call_value_wrap_touch` | 64 | 1635 | 9045 | 15/15 |
| `root_call_value_self` | 36 | 642 | 3455 | 2/2 |
| `root_frame_call` | 26 | 128 | 570 | 8/7 |
| `root_frame_create` | 26 | 128 | 570 | 6/5 |
| `root_launch_empty` | 23 | 0 | 0 | 1/1 |
| `root_launch_native` | 22 | 0 | 0 | 1/1 |
| `root_launch_code` | 35 | 302 | 1633 | 2/2 |

This family contributes 8,214 rows and 40,447 terms.

## Definition 9. Executable evidence and scope

Temporary actual matrix/recipe/permutation execution closes nineteen
admitted messages through settlement,496 visits including 15 actual
distinguished Keccak F visits. Thirteen are CALL: absent ordinary zero,
existing empty touch, absent native identity, sticky address 3 failure and
rollback, positive distinct/absent/self, positive wrap address 3 failure
without sticky, catalogue-backed STOP/undefined fault, one-hop designation,
delegated native empty code and original-native priority over stored code.
Six are CREATE: empty zero/value, collision and three nonempty constructors,
including immutable source offset 2⁶⁴−9.

Each nonempty CREATE executes the real six-opcode initcode
`5f 5f 53 60 01 5f f3`, writes byte 0 to constructor RAM and returns it.
It uses 15 execution gas plus 200 code-deposit gas. Actual 41/native address,
one immutable-input copy, mode 3 scan/44, runtime copy/hash/manifest install
and settlement all close. Promised immutable final timestamps are replayed
after real execution; frame, journal and snapshot declarations close too.
Code padding and declaration endpoints are not host authentication oracles.

Fifteen malformed cases fail local matrices: stale/overflow clocks,
unfunded/aliased/wrong-wrap transfers, invalid nonce, false/missed collision,
empty copy and nonprogressing join. Ten further cases leave actual
permutation residuals for wrong owned warmth/touch/value/kind/code, address
reply, scan handle/size or old metadata nonce. Four reserved private hint
changes preserve identical canonical receive/send packets; they are not
claims that discarded private bits reject locally. No source test files or
new theorem proofs are introduced.

Temporary artifacts are `/tmp/evm-root-message-entry-continuations.json`
(new 21 only), `evm-root-message-entry-costs.csv`,
`evm-root-message-entry-focused.json`, `evm-root-message-entry-frames.json`,
`evm-root-message-entry-report.json` and
`evm-root-message-entry-negative-report.json`. They are review artifacts,
not checked-in generated source. Common admission/catalogue adds five
components/1,280 rows/6,041 terms separately.

These executions begin at owned post-prelude admission 89/resources. They
do not establish the public state-root/input/environment/history/output/log
claims or a full transaction fee theorem. Root constructor completion and
settlement are genuine separately supplied components, not fabricated halt
boundaries. Account/storage terminal and public claim closure must still
compose with the admitted endpoints.
