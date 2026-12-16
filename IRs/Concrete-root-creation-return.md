# Root constructor completion

These five components finish an admitted CREATE message after its constructor
halts. They check runtime-code rejection and deposit, run the existing code
copy/scanner/hash services, and install the authenticated image. They emit a
[root result71](Concrete-root-native.md#definition-1-root-authorization-and-result)
directly. They do not emulate a parent frame or return a child-CREATE result.

## Definition 1. Constructor authorization and raw halt

A **root constructor context** is

`[92,run,generation,frame,target0,target1,targetTop32]`.

Root message entry derives and authenticates the target, performs creation
birth/value effects, and supplies this context before launching initcode.
Its frame is fresh and its target is canonical160-bit. The message's journal
starts at0 after the transaction prelude. Birth effects are inside that
checkpoint; prelude nonce/authorization/warming effects are outside it.

A **raw constructor halt** is the ordinary
[halt16](Concrete-frames.md#definition-2-halt-record) produced by that frame.
Nonempty output is its retired RAM view; empty output is canonical zero.
The owned opcode producer establishes status, gas32 and affordable memory
geometry. The context and halt have identical run/frame fields.

CREATE entry supplies **no root token72**. No component here produces72 or
replays16. A component that received and resent an identical16 while minting
72 could cancel its halt requirement, allowing the generic adapter to consume
an unchecked raw success. Consuming92+16 and emitting71 directly avoids this
authorization error. All five cases consume the same unique context.

## Definition 2. Constructor failure and empty success

`root_creation_failure` accepts status1 or2. A canonical two-bit port and one
affine guard admit exactly those statuses. It preserves the actual REVERT
gas/output, or the owned fault producer's zero gas/empty output, in result71
with namespace0. It adds no tick, state write or second rollback loop.
The [root settlement](Concrete-root-settlement.md) then rolls back to0.

`root_creation_empty_success` accepts status0 and literal empty output. It
preserves gas and emits successful71 at the halt clock. It skips SetCode,
preserving any actual existing code fields as required by the pinned creation
behavior. Birth effects and any constructor state changes remain for normal
root settlement/account cleanup.

## Definition 3. Runtime-code rejection

For nonempty runtime length L and remaining gas G, code is rejected when
L>24576, G<200L, or its first byte is0xef. These are the declared Osaka
deployment rules; no deferred memory allowance or code-hash gas is introduced.

`root_creation_rejected` receives the actual successful raw halt. Oversize or
unaffordable deposit already establishes rejection, so those cases omit the
byte read. Otherwise the component reads the first runtime byte inline from
the actual frame-RAM word, preserving its value at the halt clock. The inactive
history pair cancels at its supplied previous timestamp.

The result is fault71 with zero gas and empty output one clock later. This
clock increment cannot wrap; an active byte read requires a strictly older
RAM timestamp. No loader, code image or installation is performed. Root
settlement restores the owned birth/value/constructor journal.

## Definition 4. Runtime load and saved deployment93

`root_creation_load_runtime` requires0<L≤24576, G≥200L and an authenticated
first byte different from0xef. It subtracts deposit immediately. Length uses
26 bits at the incoming RAM-view port,15 bits for the admitted code size,
23 bits for200L and32 bits for gas arithmetic.

It preserves the first RAM word at halt clock c and sends the actual loader
request

`[36,run,c,c,L,1,frame,outputOffset]`.

Mode1 is the existing snapshot/hash path. The loader starts copying at c+1,
so its first source read follows the prefix read. Copy alignment, tail,
raw-code declaration, JUMPDEST scan and Keccak hashing use the shared
[code-loading](Concrete-code-loading.md) and [copy](Concrete-copy.md) families.
There is no new byte-copy loop or separate code-hash predicate here.

The **saved deployment** is

`[93,run,generation,frame,target3,ticket,postDepositGas,outputOwner,outputOffset,outputSize]`,

where ticket=c and outputOwner=frame. It preserves the complete original
runtime view. The component produces no root result until loading completes.

## Definition 5. Installation and loader identity

`root_creation_install` receives saved93 and the actual
`[40,run,ticket,endClock,newHandle,L,newHash4]` with the same run/ticket/size.
The loader clock must be strictly greater than the halt-clock ticket.

It reads the actual target's namespace16 hash and metadata at endClock,
then writes:

- Hash key1: the loader's actual newHash4.
- Metadata key2: `[currentNonce,newHandle,L,currentExists]`.

Nonce/existence are preserved from the actual current metadata, not reset
to constants. The two previous fields are journaled at indices top/top+1,
with the same canonical owner/generation header and literal keys1/2. Each
header/key/previous-value triple uses one coupled prior timestamp. The head
advances by2. Account, undo and counter timestamps exclude stale/wrapping
transitions.

The component emits successful71 one clock later with postdeposit gas and
the original runtime output view. Root creation returns that view; it does
not apply the child-CREATE convention of empty parent returndata. Retired
frame RAM remains stable while the snapshot and later public-output reader
access it.

Loader clients use actual execution-clock tickets. Initial code catalogue
joins must complete before root execution, binding expected image
handle/size/hash and advancing the root's clock. Existing executable loader
jobs follow the single EVM control timeline. These ownership/time conditions
prevent a numeric client collision from substituting an unrelated40; the
completion packet itself does not carry an entire source descriptor.
The actual code service also retains its
[immutable hash manifest](Concrete-code-manifest.md), for account binding.

## Definition 6. Physical layouts and measured costs

The first four components share twelve scalar inputs:
run,generation,frame,target3,haltClock,status,gas,outputOwner,offset,size.
Failure uses every actual halt field. Empty success uses literal status0 and
empty view, ignoring the corresponding private hints. Runtime cases bind
outputOwner directly to frame and append first RAM word4/prior timestamp,
for17 inputs total.

Install takes54 scalars: private93 without its flag (eleven fields), loader
end clock, new handle, new digest4, old digest4, old metadata4, two account
timestamps, journal top, two old undo triples12 each and two coupled undo
timestamps. The actual source is `RootCreationReturn.lean`; the focused
export is `ExportRootCreationReturn.lean`.

| Component | Inputs | Witness words | Boolean rows | Terms |
|---|---:|---:|---:|---:|
| `root_creation_failure` |12|12|1|3|
| `root_creation_empty_success` |12|8|0|0|
| `root_creation_rejected` |17|25|600|3434|
| `root_creation_load_runtime` |17|23|470|2976|
| `root_creation_install` |54|62|517|2879|

The five definitions total1,588 Boolean rows and9,292 terms. The largest
own message has15 words. Runtime load+install costs987 local rows, plus the
actual shared copy/scanner/hash/declaration visits. No Boolean Keccak
permutation or bigint multiplication is introduced.

## Definition 7. Refinement statements and concrete executions

Given an owned canonical context and raw halt, a closed completion must
return failure/empty success as described, or install exactly the returned
nonempty bytes after the exact prefix/size/deposit checks. Installation
preserves current nonce/existence and journals the actual previous fields.
Every71 is backed by consumption of a genuine raw16. Conversely, each valid
outcome with sufficient timestamp/allocator capacity has the corresponding
finite implementation and shared service trace. General refinement remains
for the later proof phase.

Fifteen actual pipelines pass, using real RETURN/REVERT/fault components,
root completion, copy, snapshot scanning, native-backed hashing, code-buffer
declarations, inline installation and root settlement. Cases cover offsets
at word boundaries, sizes1/23/32/33/136/137 and24576, empty runtime,
nonempty REVERT, forbidden prefix, oversized code and unfunded deposit.

Thirteen malformed cases reject. Fake failure/empty paths cannot authorize
an actual nonempty success. False prefix claims fail actual RAM histories;
a changed installed digest fails the real40 receipt. Old loader clocks,
journal overflow, stale prefix stamps and wrong conformation choices fail
their local conditions, and changed output views fail permutation matching.
Each positive hashed case checks native permutation count=floor(L/136)+1
and exact remaining gas G−200L.

These executions have explicit constructor-context, upstream execution/RAM,
account/undo and resource-declaration boundaries. They do not establish full
message admission, public state-root/input/output binding or complete EVM
refinement. Temporary artifacts remain under
`/tmp/evm-root-creation-return-{source.json,linked.json,costs.csv,report.json,frames.json}`.
No proof or source-test files are added.
