# Root CALL resolution, effects and launch

## Definition 1. Admitted message

This family continues the clean [message admission](Concrete-root-admission.md#definition-1-scope-and-prelude).
StateRootBefore is after the transaction prelude and before message effects.
The prelude authenticates nonce/authorization changes, initial access warmth,
immutable input and environment. Root execution has depth0 and static=false.
The gas in authorization89 is the full admitted execution gas, below2³².
These components charge no CALL-opcode access/value/new-account fee, do not
apply the63/64 forwarding cap, and add no stipend. They do not implement
transaction validation, fee accounting or public root acceptance.

A component consists of its finite matrix and resource ports; a visit is
one instance of that component. The family has twelve components: two
resolution components, five effect components and five frame/launch
components. The two CREATE frame/launch paths are shared with the
[CREATE entry family](Concrete-root-creation-entry.md).

## Definition 2. Entry work91

The exact28-word packet is

`[91,stage,run,generation,frame,clock,kind,caller3,target3,value4,gas,`
`inputOwner,inputOffset,inputSize,codeAddress3,codeHandle,codeSize,`
`originalNative,emptyTouchCandidate]`.

Physical inputs0…26 are this payload without91. Thus clock is input4,
run1, generation2, frame3, caller6…8, target9…11, value12…15, gas16,
input view17…19, code address20…22, handle23, size24, native25 and touch26.
Addresses are160-bit numeric values in three low-first limbs; EVM words
use four low-first limbs. Admission and exact91 matching establish the
field domains. No discarded private field can reappear in an outgoing
packet: literal kind/value and self-alias fields are reconstructed on
both sides.

Stages0/1/2 mean original resolution/delegated resolution/message effects;
7/8 mean fresh-frame initialization/launch. These are linear owned
continuations, not private permission bits. Every continuation is consumed
once. Original code selection fields are zero at stage0.

## Definition 3. Original and delegated resolution

`root_call_resolve` has43 scalar inputs: the27-word payload, target
metadata `[nonce,handle,size,exists]` at27…30, balance31…34, immutable
code properties35…38 and four prior timestamps39…42 for metadata,
balance, properties and warmth. It advances clock once and preserves gas.

The original target is native exactly for addresses1…17 or256. Native
selection has priority over stored code. Otherwise only a23-byte image
requires a properties read: namespace7/key0 records the genuine scanner's
7702 designation target and marker. A designation performs one hop; there
is no recursive designation lookup. An original native target launches its
native implementation. A designation to a native address selects empty
code, as required by the frozen7702 profile, and does not invoke that native.

Metadata and prelude warmth14=1 are always authenticated. Balance is read
only for zero value and existing nonce0/size0 metadata, to distinguish an
empty account. Properties are read only for nonnative size23. Inactive
resource pairs have identical timestamps and values and cancel exactly.
Active reads require previous timestamp < clock; values remain unchanged.

`root_call_resolve_delegate` has33 inputs: payload27, selected metadata4
and metadata/warmth timestamps2. It authenticates destination warmth1,
reads metadata only for a nonnative destination, advances clock once and
selects actual code handle/size. No new access fee or warm journal belongs
after the prelude checkpoint.

The owned empty-touch candidate is true for a zero-value existing empty
account or a zero-value absent original native target. An absent ordinary
zero-value CALL does not materialize its target.

## Definition 4. First message effects

Resolution and catalogue loading are read-only. The effect prefix therefore
owns literal journal head0 and unused zero cells in namespaces8/9/10.
The root admission journal declaration includes every later used index,
including entries subsequently undone. Lifecycle touched/sticky entries
are initially0 at this clean transaction boundary; nonce/authorization and
warm-set prelude changes are outside the message journal.

The five components are:

| Component | Inputs | Effect |
| --- | ---: | --- |
| `root_call_zero_plain` | 27 | V=0, no owned touch candidate; no account write or clock tick |
| `root_call_zero_touch` | 32 | metadata4 and stamp; materialize an absent native E, journal T, set sticky R only at address3 |
| `root_call_value_distinct` | 42 | sender balance4, recipient balance4, recipient metadata4, three stamps; debit/credit and materialize E when absent |
| `root_call_value_wrap_touch` | 42 | same layout; a positive modulo2²⁵⁶ recipient balance wraps to0 with nonce/size0 and E1, so journal T |
| `root_call_value_self` | 32 | balance4 and stamp; authenticate funding, preserve the same account |

Every positive case requires V>0 and actual sender balance ≥ V. Distinct
and self cases bind actual address inequality/equality. Positive credits
are modulo2²⁵⁶ without a total-supply admission assumption. The ordinary
distinct case rejects the wrap-empty case. Positive AddBalance never sets
sticky R, including address3. Zero-value TouchBalance at address3 does set
R, and R has no undo entry.

Distinct transfers journal sender/recipient balances at0/1. At2 they
journal either absent metadata or wrap-empty T; an inactive third entry
cancels exactly. Zero touches journal optional absent metadata at0, then T
at index1 if metadata changed or0 otherwise. Every undo entry stores the
actual owner/generation/namespace, key and old value in one coupled
8/9/10 record. Clock advances once for timed effects. Self transfer has no
journal entry and cannot manufacture duplicate writes to the same cell.

## Definition 5. Fresh frame

`root_frame_call` and `root_frame_create` each take the27-word payload and
advance clock once. Their scratch4 inputs are actual fresh zero histories,
closed by admission's declaration demand, not new initialization hints.

| Cold key | CALL | CREATE |
| --- | --- | --- |
| 30 ADDRESS | target160 | target160 |
| 33 CALLER | caller160 | caller160 |
| 34 CALLVALUE | value256 | value256 |
| 36 CALLDATASIZE | inputSize64 | default0 |
| 3d RETURNDATASIZE | default0 | default0 |
| 100 calldata descriptor | `[owner,offset,size,2]` | default0 |
| 101 returndata descriptor | default0 | default0 |
| 102 execution context | target160 + generation64, static0 | same |
| 103 refund | message-local default0 | default0 |
| 104 depth | default0 | default0 |

Default fields use their genuine fresh scratch zeros without redundant
writes. CALL emits root token `[72,run,frame]`. CREATE emits only
`[92,run,generation,frame,target3]`; it never emits72. Constructor deployment
owns result71 directly and cannot use an unchecked raw halt through the
ordinary root adapter. There is no synthetic parent or child-kind25 token.

## Definition 6. Launch

`root_launch_empty` takes27 inputs, binds K=S=native=0, and emits actual
success halt16 at unchanged clock/full gas. `root_launch_native` takes27,
binds CALL/native1/K=S0, and emits actual30 for the original target, using
the full gas and immutable calldata descriptor. `root_launch_code` takes32:
payload27, actual raw ROM word4 and prior timestamp. It requires size>0,
reads ROM namespace5/handle/index0, advances clock, and emits the actual
fetched opcode byte at PC1 with height0/paid-memory0. Undefined bytes use
shared fault65536 with gas0. There is no guessed conformation tag.

## Definition 7. Refinement and remaining boundary

The intended unproved refinement composes authenticated resolution,
message effects, initialized frame execution and root settlement. Failure
runs actual journal undo to0, restoring value/materialization/T while
preserving nonjournaled R. Account clearing therefore uses postrollback
raw endpoints, and prelude sender nonce/authorization/warm effects survive.

This family does not itself authenticate StateRootBefore/After, immutable
input bytes/environment, historical data or output/log public claims.
Those owned admission resources, code catalogue/manifests, actual scratch
and journal declaration closures, account/storage terminals and settlement
must all be linked. Initial code-catalogue40 joins dominate execution clock;
Code40 is consumed once, never substituted by a later constructor result.

## Definition 8. Measured concrete cost

These are actual compiled sparse matrices, before any baseline Boolean
proof connection. Pure/native callees and repeated execution visits are
separate from this catalogue cost. All entry packets fit28 words; the
existing library native receipt maximum remains52.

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
admitted messages through settlement,496 visits including15 actual
distinguished Keccak F visits. Thirteen are CALL: absent ordinary zero,
existing empty touch, absent native identity, sticky address3 failure and
rollback, positive distinct/absent/self, positive wrap address3 failure
without sticky, catalogue-backed STOP/undefined fault, one-hop designation,
delegated native empty code and original-native priority over stored code.
Six are CREATE: empty zero/value, collision and three nonempty constructors,
including immutable source offset2⁶⁴−9.

Each nonempty CREATE executes the real six-opcode initcode
`5f 5f 53 60 01 5f f3`, writes byte0 to constructor RAM and returns it.
It uses15 execution gas plus200 code-deposit gas. Actual41/native address,
one immutable-input copy, mode3 scan/44, runtime copy/hash/manifest install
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
(new21 only), `evm-root-message-entry-costs.csv`,
`evm-root-message-entry-focused.json`, `evm-root-message-entry-frames.json`,
`evm-root-message-entry-report.json` and
`evm-root-message-entry-negative-report.json`. They are review artifacts,
not checked-in generated source. Common admission/catalogue adds five
components/1,280 rows/6,041 terms separately.

These executions begin at owned post-prelude admission89/resources. They
do not establish the public state-root/input/environment/history/output/log
claims or a full transaction fee theorem. Root constructor completion and
settlement are genuine separately supplied components, not fabricated halt
boundaries. Account/storage terminal and public claim closure must still
compose with the admitted endpoints.
