# Frame exit and parent resumption

## Definition 1. Frame

A **frame** is one contract execution context with a globally fresh 64-bit
identifier. Its mutable byte memory occupies namespace 0 with that identifier
as owner. Its operand stack occupies namespace 3. Namespace 4 contains frame
fields. The hot-control token, flag 2, selects the unique next worker of that
frame. The frame identifier is never recycled during the linked execution.
A root frame and a child created by a CALL-family operation use the same
terminal opcode workers described below.

## Definition 2. Halt record

A **halt record** is the flag-16 tuple

`[16, run, frame, clock, status, gas, returnOwner, returnOffset, returnSize]`.

`status = 0` denotes success, `status = 1` an explicit REVERT, and `status = 2`
an exceptional failure. `gas < 2³²` is the unused gas. An exceptional failure
has zero gas and an empty return slice. RETURN and REVERT preserve gas after
immediate memory expansion. STOP succeeds with an empty return slice.

For a nonempty slice, `returnOwner = frame`, and the bytes are the interval
`[returnOffset, returnOffset + returnSize)` of its namespace-0 RAM. The frame
is **retired** when it emits this record: it emits no hot-control token and
cannot write that RAM again. Later workers may read it and advance its history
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

The following eight workers are concrete finite circuits with executable
witness recipes. They consume [hot control](#definition-1-frame), authenticate
stack operands through inline namespace-3 history pairs, and produce a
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

All eight workers share 22 physical 64-bit input words:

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

## Definition 6. Saved CALL continuation (proposed interface)

A **saved CALL continuation** describes the suspended parent of a CALL-family
child. This interface is a coordination proposal, not an implemented entry or
return consumer. CREATE and the root boundary remain separate cases.
Frame entry would emit `[25,run,childFrame]` and initialize three immutable
namespace-4 cells owned by `childFrame`:

| Key | Four scalar limbs |
| --- | --- |
| `0x110` | parent frame, parent code owner, parent code size, parent resume PC |
| `0x111` | parent gas after forwarding, parent height including result slot, parent paid words, parent resume dispatch |
| `0x112` | caller output byte offset, caller output byte limit, saved journal mark, reserved zero |

Gas is 32 bits, height 11, paid words 21, dispatch 16 and output geometry 26.
A zero output limit ignores the original full-width output offset, so entry
stores canonical zero there. Entry must already pay for the output range,
reserve the stack result slot, bind the permitted resume dispatch, and save the
journal mark before child effects. Success writes the result bit one; either
failure writes zero. The parent gas is the checked 32-bit sum of the saved gas
and the returned child gas.

Success preserves the shared journal head, adds the signed 64-bit child refund
field `0x103` to the parent's field with signed-overflow exclusion, and consumes
the child refund. REVERT and exception discard that child refund and run the
existing flag-9 rollback cursor from flag-21 head to the saved mark. Only the
flag-8 completion restores the head and supplies the post-rollback clock.
REVERT retains its output and unused gas; exception has empty output and gas 0.

Both paths update the parent's return descriptor `0x101` to
`[returnOwner,returnOffset,returnSize,0]` and its RETURNDATASIZE field `0x3d` to
the complete return size. They copy `min(returnSize,callerOutputLimit)` bytes to
the already-paid parent range using the shared copy engine. The descriptor
retains the complete size, even when the copied prefix is smaller. Pending
flags 26 and 27 can suspend resumption during rollback and the whole copy.
Only completion of both operations emits parent hot control, with the actual
completion clock. The globally fresh child frame identifies these tickets.

## Boundary obligations

The terminal batch does not claim a full frame-lowering theorem. Frame entry,
root acceptance, CALL continuation consumption, refund merge/discard, journal
rollback, parent descriptor updates and parent resumption remain unimplemented
here. The proposed continuation above must be agreed before that second batch.

Resource declarations must cover every RAM word that can back the final return
view and every later read, initially zeroing undeclared-at-entry bytes through
the existing RAM declaration protocol. Frame identifiers and continuation
channels must be owned by their linked implementations. No worker may mutate
retired return-data RAM. The existing generic halt producers and these terminal
workers must be linked to exactly the intended root or child consumer.

## Measured concrete costs

The factory `frameExitWorkers` returns only eight added workers and no baseline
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
