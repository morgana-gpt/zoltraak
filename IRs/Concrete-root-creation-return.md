# Root constructor completion

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

These five components finish an admitted CREATE message after its constructor
halts. They check runtime-code rejection and deposit, run the existing code
copy/scanner/hash services, and install the authenticated image. They emit a
[root execution result (channel flag 71)](Concrete-root-native.md#definition-1-root-authorization-and-result)
directly. They do not emulate a parent frame or return a child-CREATE result.

## Definition 1. Constructor authorization and raw halt

A **root constructor context** is

`[92, run, generation, frame, target0, target1, targetTop32]`.

Root message entry derives and authenticates the target, performs creation
birth/value effects, and supplies this context before launching initcode.
Its frame is fresh and its target is canonical 160-bit. The message's journal
starts at 0 after the transaction prelude. Birth effects are inside that
checkpoint; prelude nonce/authorization/warming effects are outside it.

A **raw constructor halt** is the ordinary
[halt 16](Concrete-frames.md#definition-2-halt-record) produced by that frame.
Nonempty output is its retired RAM view; empty output is canonical zero.
The owned opcode producer establishes status, 32-bit gas and affordable memory
geometry. The context and halt have identical run/frame fields.

CREATE entry supplies **no root token 72**. No component here produces 72 or
replays 16. A component that received and resent an identical 16 while minting
72 could cancel its halt requirement, allowing the generic adapter to consume
an unchecked raw success. Consuming 92+16 and emitting 71 directly avoids this
authorization error. All five cases consume the same unique context.

## Definition 2. Constructor failure and empty success

`root_creation_failure` accepts status 1 or 2. A canonical two-bit port and one
affine guard admit exactly those statuses. It preserves the actual REVERT
gas/output, or the owned fault producer's zero gas/empty output, in execution result (channel flag 71)
with namespace 0. It adds no tick, state write or second rollback loop.
The [root settlement](Concrete-root-settlement.md) then rolls back to 0.

`root_creation_empty_success` accepts status 0 and literal empty output. It
preserves gas and emits successful 71 at the halt clock. It skips SetCode,
preserving any actual existing code fields as required by the pinned creation
behavior. Birth effects and any constructor state changes remain for normal
root settlement/account cleanup.

## Definition 3. Runtime-code rejection

For nonempty runtime length L and remaining gas G, code is rejected when
L>24576, G<200L, or its first byte is 0xef. These are the declared Osaka
deployment rules; no deferred memory allowance or code-hash gas is introduced.

`root_creation_rejected` receives the actual successful raw halt. Oversize or
unaffordable deposit already establishes rejection, so those cases omit the
byte read. Otherwise the component reads the first runtime byte inline from
the actual frame-RAM word, preserving its value at the halt clock. The inactive
history pair cancels at its supplied previous timestamp.

The result is fault 71 with zero gas and empty output one clock later. This
clock increment cannot wrap; an active byte read requires a strictly older
RAM timestamp. No loader, code image or installation is performed. Root
settlement restores the owned birth/value/constructor journal.

## Definition 4. Runtime load and deployment continuation (channel flag 93)

`root_creation_load_runtime` requires 0<L≤24576, G≥200L and an authenticated
first byte different from 0xef. It subtracts deposit immediately. Length uses
26 bits at the incoming RAM-view port,15 bits for the admitted code size,
23 bits for 200L and 32 bits for gas arithmetic.

It preserves the first RAM word at halt clock c and sends the actual loader
request

`[36, run, c, c, L, 1, frame, outputOffset]`.

Mode 1 is the existing snapshot/hash path. The loader starts copying at c+1,
so its first source read follows the prefix read. Copy alignment, tail,
raw-code declaration, JUMPDEST scan and Keccak hashing use the shared
[code-loading](Concrete-code-loading.md) and [copy](Concrete-copy.md) families.
There is no new byte-copy loop or separate code-hash predicate here.

The **saved deployment** is

`[93, run, generation, frame, target[3], ticket, postDepositGas, outputOwner, outputOffset, outputSize]`,

where ticket=c and outputOwner=frame. It preserves the complete original
runtime view. The component produces no root result until loading completes.

## Definition 5. Installation and loader identity

`root_creation_install` receives saved 93 and the actual
`[40, run, ticket, endClock, newHandle, L, newHash4]` with the same run/ticket/size.
The loader clock must be strictly greater than the halt-clock ticket.

It reads the actual target's namespace 16 hash and metadata at endClock,
then writes:

- Hash key 1: the loader's actual newHash 4.
- Metadata key 2: `[currentNonce, newHandle, L, currentExists]`.

Nonce/existence are preserved from the actual current metadata, not reset
to constants. The two previous fields are journaled at indices top/top+1,
with the same canonical owner/generation header and literal keys 1/2. Each
header/key/previous-value triple uses one coupled prior timestamp. The head
advances by 2. Account, undo and counter timestamps exclude stale/wrapping
transitions.

The component emits successful 71 one clock later with postdeposit gas and
the original runtime output view. Root creation returns that view; it does
not apply the child-CREATE convention of empty parent returndata. Retired
frame RAM remains stable while the snapshot and later public-output reader
access it.

Loader clients use actual execution-clock tickets. Initial code catalogue
joins must complete before root execution, binding expected image
handle/size/hash and advancing the root's clock. Existing executable loader
jobs follow the single EVM control timeline. These ownership/time conditions
prevent a numeric client collision from substituting an unrelated 40; the
completion packet itself does not carry an entire source descriptor.
The actual code service also retains its
[immutable hash manifest](Concrete-code-manifest.md), for account binding.

## Definition 6. Physical layouts and measured costs

The first four components share twelve scalar inputs:
run,generation,frame,target 3,haltClock,status,gas,outputOwner,offset,size.
Failure uses every actual halt field. Empty success uses literal status 0 and
empty view, ignoring the corresponding private hints. Runtime cases bind
outputOwner directly to frame and append first RAM word 4/prior timestamp,
for 17 inputs total.

Install takes 55 scalars: the former 54-word prefix below, followed by previous journal frontier at word 54. The [frontier guard](Concrete-journal-frontier.md) uses loader completion clock 11. The retained prefix is private 93 without its flag (eleven fields), loader
end clock, new handle, new four-limb digest, old four-limb digest, old metadata 4, two account
timestamps, journal top, two old undo triples 12 each and two coupled undo
timestamps. The actual source is `RootCreationReturn.lean`; the focused
export is `ExportRootCreationReturn.lean`.

| Component | Inputs | Witness words | Boolean rows | Terms |
|---|---:|---:|---:|---:|
| `root_creation_failure` |12|12|1|3|
| `root_creation_empty_success` |12|8|0|0|
| `root_creation_rejected` |17|25|600|3434|
| `root_creation_load_runtime` |17|23|470|2976|
| `root_creation_install` |55|62|517|2879|

The five definitions total 1,588 Boolean rows and 9,292 terms. The largest
own message has 15 words. Runtime load+install costs 987 local rows, plus the
actual shared copy/scanner/hash/declaration visits. No Boolean Keccak
permutation or bigint multiplication is introduced.

## Definition 7. Refinement statements and concrete executions

Given an owned canonical context and raw halt, a closed completion must
return failure/empty success as described, or install exactly the returned
nonempty bytes after the exact prefix/size/deposit checks. Installation
preserves current nonce/existence and journals the actual previous fields.
Every 71 is backed by consumption of a genuine raw 16. Conversely, each valid
outcome with sufficient timestamp/allocator capacity has the corresponding
finite implementation and shared service trace. General refinement remains
for the later proof phase.

Fifteen actual pipelines pass, using real RETURN/REVERT/fault components,
root completion, copy, snapshot scanning, native-backed hashing, code-buffer
declarations, inline installation and root settlement. Cases cover offsets
at word boundaries, sizes 1/23/32/33/136/137 and 24576, empty runtime,
nonempty REVERT, forbidden prefix, oversized code and unfunded deposit.

Thirteen malformed cases reject. Fake failure/empty paths cannot authorize
an actual nonempty success. False prefix claims fail actual RAM histories;
a changed installed digest fails the real 40 receipt. Old loader clocks,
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
