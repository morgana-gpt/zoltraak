# Frame exit and parent resumption

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

## Definition 1. Frame

A **frame** is one contract execution context with a globally fresh 64-bit
identifier. Its mutable byte memory occupies namespace 0 with that identifier
as owner. Its operand stack occupies namespace 3. Namespace 4 contains frame
fields. The hot-control token, channel flag 2, selects the unique next component of that
frame. The frame identifier is never recycled during the linked execution.
A root frame and a child created by a CALL-family operation use the same
terminal opcode components described below.

## Definition 2. Halt record

A **halt record** is the channel flag 16 tuple

`[16, run, frame, clock, status, gas, returnOwner, returnOffset, returnSize]`.

`status = 0` denotes success, `status = 1` an explicit REVERT, and `status = 2`
an exceptional failure. `gas < 2³²` is the unused gas. An exceptional failure
has zero gas and an empty return slice. RETURN and REVERT preserve gas after
immediate memory expansion. STOP succeeds with an empty return slice.

For a nonempty slice, `returnOwner = frame`, and the bytes are the interval
`[returnOffset, returnOffset + returnSize)` of its namespace 0 RAM. The frame
is **retired** when it emits this record: it emits no hot-control token and
cannot write that RAM again. Later components may read it and advance its history
timestamps. Its byte values remain immutable. This view creates return data
without a RAM-to-RAM copy. An empty slice is canonically `(0, 0, 0)`.

## Definition 3. Paid memory extent

The **paid memory extent** is the hot-control field `oldWords < 2²¹`. Bytes below
`32 · oldWords` have already been charged. For nonempty offset `o` and length
`n`, let `required = ceil((o+n)/32)` and `C(w) = 3w + floor(w²/512)`. Memory
expansion deducts exactly `C(max(oldWords,required)) − C(oldWords)` immediately.
RETURN and REVERT have no other gas charge. The initial frame gas is strictly
less than 2³²; the frame invariant `C(oldWords)+gas ≤ initialGas` makes an
unaffordable nonempty range outside the admitted 26-bit byte geometry fail.
The existing `memory_grow` and `memory_quote` helpers check this arithmetic.
The 21-by-22-bit growth product remains marked for efficiency review.

## Definition 4. Terminal opcode conformations

The following eight components are concrete finite circuits with executable
witness recipes. They consume [hot control](#definition-1-frame), authenticate
stack operands through inline namespace 3 history pairs, and produce a
[halt record](#definition-2-halt-record). There is no next-code fetch.

| Opcode | Conformation | Accepted transition |
| --- | --- | --- |
| RETURN `0xf3`, REVERT `0xfd` | 1: empty | The second operand is zero. Its history word is literally zero. The offset operand is ignored and need not be read or bounded. |
| Both | 2: within | Both complete 256-bit operands are authenticated; their high 230 bits are zero, length is positive, and `required ≤ oldWords`. Gas is unchanged. |
| Both | 3: grow | Both complete operands are authenticated. An ordinary call to `memory_grow(gas,oldWords,offset,length)` checks their full-width bounds and binds exact affordability, returned gas and the new extent. |
| Both | pessimistic | Stack underflow/overflow, or an authenticated nonempty range for which `memory_quote` returns failure. Produces status 2, gas 0, empty data. |

Success requires stack height between 2 and 1024. The high bits of the raw
height and gas carriers are explicitly zero. A visit uses the incoming clock
for all active history accesses and emits clock plus one; carry is excluded.
A pessimistic visit authenticates length only when the source height is valid,
and authenticates offset only when that length is nonzero. Inactive history
pairs cancel with the actual supplied prior timestamp and value. Thus an
arbitrary 256-bit offset with zero length cannot manufacture an exception.

The source parameters remain full 256-bit words until their bounds are checked.
There is no source RAM access, byte loop, synthetic memory service call, code
fetch, or successor dispatch choice. A nonempty retired-RAM view is bounded by
the new paid extent even though the dying frame no longer passes that extent
through hot control.

## Definition 5. Terminal witness inputs

All eight components share 22 physical 64-bit input words:

| Words | Meaning |
| --- | --- |
| 0–7 | run, frame, code owner, clock, next PC, gas, stack height, code size |
| 8–11 | full offset, four low-first limbs |
| 12–15 | full length, four low-first limbs |
| 16–17 | previous offset/length stack timestamps |
| 18 | old paid memory words |
| 19–21 | expected memory quote gas, extent and failure bit |

The grow conformation uses words 19 and 20 for the actual `memory_grow` gas and new extent results. The
pessimistic conformation uses all three helper results. The helper call receipt,
not an unchecked hint, binds these results. Other conformations ignore them.
For the empty conformation the authenticated length word is constant zero;
words 12–15 are unused witness inputs. Unused offset inputs are unconstrained.
Stack operand records retain their values and advance their timestamps only
when active.

## Definition 6. Saved CALL continuation

A **saved CALL continuation** describes the suspended parent of a CALL-family
child. The shared return consumer is implemented; CALL entry, CREATE and the
root boundary remain separate obligations. Entry emits `[25, run, childFrame]`
and initializes three immutable namespace 4 cells owned by `childFrame`:

| Key | Four scalar limbs |
| --- | --- |
| `0x110` | parent frame, parent code owner, parent code size, parent resume PC |
| `0x111` | parent gas after forwarding, parent height including result slot, parent paid words, parent resume dispatch |
| `0x112` | caller output byte offset, caller output byte limit, saved journal mark, reserved zero |

Gas is 32 bits, height 11, paid words 21 and output geometry 26. The dispatch
is at most 65536: an ordinary dispatch is one byte, and 65536 selects shared
exceptional handling. Entry authenticates and stores the cached successor byte
directly, and binds the saved resume PC to the byte
following that successor. If it saves dispatch 65536, resumption supplies gas
zero regardless of the otherwise returned gas.

A zero output limit ignores the original full-width output offset, so entry
stores canonical zero there. Entry already pays for the complete output
range, reserves the parent result slot, and snapshots the journal mark before
child effects. Parent height includes the result slot, whose key is height−1.
Parent and child frame identifiers differ. All three saved cells are written
at one timestamp by entry and accessed together only by the return consumer.
Their coupled-access invariant permits one common timestamp input/check.

## Definition 7. Parent resumption

A **parent resumption** is the continuation constructed by one of the two
shared return-start components. It authenticates [the halt record](#definition-2-halt-record),
[saved parent cells](#definition-6-saved-call-continuation), and current parent
result/return-descriptor/RETURNDATASIZE records. It updates those records at the
halt clock, but emits no parent hot-control token yet. Both start components check
that parent height is between 1 and 1024 and bind the parent's gas to the exact
32-bit sum of saved parent gas and returned child gas, excluding carry. A
shared-fault continuation instead receives gas zero as specified above.

`frame_call_return_success` consumes status 0. It writes result bit one,
preserves the shared journal head, and adds child refund field `0x103` to the
parent's field with signed-64 overflow exclusion. Refund high limbs are
literal zero resource fields. The child refund value remains in its retired
frame history, but the consumed channel flag 25 token prevents a second merge.

`frame_call_return_failure` consumes status 1 or 2 and writes result bit zero.
It does not access either refund field. Thus REVERT and exception discard the
child refund without altering the parent's accumulated refund. Status 1
retains the complete output and unused gas. Status 2 is explicitly constrained
to gas zero and canonical empty output. The component consumes channel flag 21 journal
head `top`, checks `mark ≤ top`, and starts existing rollback with
`[9, run, haltClock+1, top, mark, childFrame]`.

Both start components replace the parent's return descriptor `0x101` by
`[returnOwner, returnOffset, returnSize, 0]` and RETURNDATASIZE field `0x3d` by
`[returnSize, 0, 0, 0]`. They copy exactly `min(returnSize,callerOutputLimit)` bytes
to the already-paid parent RAM range. The descriptor retains the complete
size when the copied prefix is smaller. A nonempty view has owner equal to
child frame; an empty view has canonical owner/offset zero. The two frame
identifiers differ, so this prefix copy proceeds forward without aliasing.

## Definition 8. Rollback and copy continuations

A **rollback continuation** retains [parent resumption](#definition-7-parent-resumption)
while failure is undone. Its channel flag 26 tuple is

`[26, run, childFrame, copyTicket, dispatch, parentFrame, codeOwner, PC, gas, height, codeSize, paidWords, returnOwner, returnOffset, copySize, outputOffset, mark]`.

The existing rollback components return `[8, run, childFrame, clock, mark]` only at the
saved mark. `frame_call_return_after_rollback` consumes both exact tuples,
restores `[21, run, endClock, mark]`, and starts copying with this returned clock. This is
the third and last new shared consumer ID.

A **copy continuation** uses the existing channel flag 7 protocol:

`[7, run, copyTicket, dispatch, parentFrame, codeOwner, PC, gas, height, codeSize, paidWords]`.

The whole-copy ticket is the return-start halt clock. On success the copy
cursor starts at halt clock plus one; after failure it starts at rollback's
completion clock, explicitly checked strictly greater than that ticket. Every
internal copy batch uses its later starting clock as a different ticket. A
fresh frame identifier alone would not guarantee this clock inequality.
The existing shared `copy_resume` consumes only the whole-ticket completion
`[6, run, copyTicket, clock]` and emits parent hot control with that exact final
clock. Empty copies also pass through shared `copy_slice_done`; no extra
frame-specific empty-copy or copy-completion ID is introduced. channel flag 27 is unused.

## Definition 9. Shared return witness inputs

The success start uses 40 physical 64-bit input words; failure appends previous journal frontier at word 40, for 41 words. The [frontier guard](Concrete-journal-frontier.md) binds it to the halt clock.

| Words | Meaning |
| --- | --- |
| 0–7 | run, child frame, halt clock, status, child gas, return owner, return offset, full return size |
| 8–11 | saved parent frame, code owner, code size, resume PC |
| 12–15 | saved parent gas, height, paid words, dispatch |
| 16–18 | saved output offset, output limit, journal mark |
| 19–22 | prior result, descriptor, RETURNDATASIZE and common saved-cell timestamps |
| 23–26 | child refund, parent refund, child refund timestamp, parent refund timestamp |
| 27 | current journal top, failure only |
| 28–31 | current parent result-slot value |
| 32–35 | current parent descriptor value |
| 36–39 | current parent RETURNDATASIZE value |
| 40 | previous journal frontier, failure only |

Unused refund inputs on failure are neither read nor constrained. Their
records remain unchanged. Success has no journal-head port. The rollback
completion component takes the sixteen scalar channel flag 26 fields followed by the
completion clock; its channel flag 8 receipt binds the same run, child frame and mark.

## Boundary obligations

These components are concrete resource kernels, not a proved complete frame
lowering. Entry and root acceptance are absent. Entry must authenticate the
saved successor/PC, snapshot the mark, initialize signed refund zero for the
child, pay the caller output range, reserve the result slot, and establish the
coupled timestamp invariant. Correct gas forwarding, CALL-family argument
counts and call-depth/balance/static failure dispatch remain entry obligations.
CREATE has different result/code-deposit behavior and must use a separate
entry/exit case. Resource bound and equivalence statements remain unproved.

Resource declarations cover every RAM word backing a return view, every later
read, saved context fields and final retired-frame records. Initial RAM bytes
are zero through the existing declaration protocol. **Frame/resource owners
must be globally unique throughout the linked execution**, including across
runs: the memory-history tuple has no run field. Retired RAM identifiers are
never recycled or mutated. Flags 25/26 are owned over every tuple their
implementations can emit, and the child is resumed or accepted only once.
Rollback and copy families retain their existing channel-ownership contracts.
The generic halt producers and terminal components must be linked to exactly the
intended root or child consumer.

## Measured concrete costs

The factory `frameExitWorkers` returns only eight added components and no baseline
entries. Both terminal opcodes have identical per-conformation sizes:

| Conformation | Boolean rows | Witness words | Sends / receives | Largest tuple |
| --- | ---: | ---: | ---: | ---: |
| Empty | 235 | 13 | 2 / 2 | 11 |
| Within | 1199 | 29 | 3 / 3 | 11 |
| Grow | 566 | 29 | 4 / 3 | 14 |
| Pessimistic | 836 | 33 | 4 / 3 | 15 |

The ordinary growth call additionally executes the existing 3121-row
`memory_grow`; a pessimistic visit executes the existing 3487-row
`memory_quote`. These are shared helper IDs, not eight additional copies.
Grow delegates complete source bounds and new-extent geometry to its call
receipt instead of repeating their constraints in the caller. Resource pairs
and helper call/return messages are included in the reported port counts.

`lake build ZkEvm.Circuit.FrameExit` passes. The Rust compiler produced these
actual finite matrices, and its executable witness kernels and local matrix
validation accepted empty views with maximum 256-bit offsets, within/growth
views, stack failure, oversized offsets and unaffordable growth. No proof
integration, Boolean proof expansion, or test theorem/file was added.


The factory `frameReturnWorkers` adds three shared protocol components:

| Component | Boolean rows | Witness words | Sends / receives | Largest tuple |
| --- | ---: | ---: | ---: | ---: |
| CALL success | 1443 | 53 | 10 / 10 | 12 |
| CALL failure | 1696 | 53 | 8 / 9 | 17 |
| After rollback | 65 | 18 | 3 / 2 | 17 |

Success has eight inline resource interactions: three saved context cells,
parent result, descriptor, size and two refund fields. Failure has the first
six plus the journal-head/rollback protocol. The three ID costs exclude the
shared per-entry rollback visits and per-word copy visits; they do not hide
read/write service components or duplicate copy implementations.


`lake build ZkEvm.Circuit.FrameReturn` passes. Executable RETURN/REVERT/fault
kernels were linked through these consumers to the existing rollback and copy
kernels. Actual matrices accepted success, explicit REVERT through two undo
entries, exceptional failure, shared-fault successor dispatch, and positive
and negative merged refunds. Exact terminal/rollback/copy continuation tuples
matched, and the outer permutation boundary closed against declared initial
and final resource records. In the nonempty cases a full return size of 44
was preserved while 43 bytes were copied; final parent clocks came from copy
completion after any rollback. Failure retained the parent's original refund.
Signed overflow, gas overflow, an invalid dispatch/status, parent-child
aliasing, an absent parent result slot and a nonadvancing rollback clock were
rejected by matrix validation. No proof integration or test theorem/file was
added. These witness checks establish concrete kernel execution and boundary
linkage for the stated cases, not a general EVM/frame correctness theorem.
