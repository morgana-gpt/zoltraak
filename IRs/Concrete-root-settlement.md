# Root result and journal settlement

These three components connect a [root execution result](Concrete-root-native.md#definition-1-root-authorization-and-result)
to the existing undo loop. Success preserves the execution's state and reads
its actual refund counter. REVERT and fault restore the journal to its initial
mark before producing a settled result. This is message execution settlement;
transaction admission, fee/refund-cap arithmetic and public state/output
authentication remain the enclosing program's work.

## Definition 1. Admission and ownership contract

An **admitted message** has one fresh root frame, an initially empty journal
and one owned [root-frame token 72](Concrete-root-native.md#definition-1-root-authorization-and-result).
Root admission must initialize the journal head `[21, run, 0, 0]`. The root frame
and token cannot be reassigned to a child. The existing root transport consumes
that token exactly once and supplies execution result (channel flag 71).

The **journal head** is `[21, run, frontier, top]`, where `top` is the next undo index. Settlement checks frontier ≤ the authenticated result clock; it never returns a head packet. See the [frontier protocol](Concrete-journal-frontier.md).
Actual execution appends journal header/key/previous-value triples and owns
their production. The [undo protocol](Concrete-storage.md) restores those
entries in reverse order. A supplied private header cannot replace an owned
execution entry. Lifecycle namespace 22 only journals keys 0/1/2; the
[sticky-touch key 3](Concrete-resources.md#account-lifecycle-and-transaction-end-clearing)
is never an undo target.

This stage consumes the final journal-head token. It does not return a head
that could authorize further execution writes. Journal-cell declarations,
frame histories, RAM and stack declarations must still close in the enclosing
program. Retirement of the head does not close those histories by itself.

## Definition 2. Settled result (channel flag 88)

A **settled result** is the eleven-word tuple

`[88, run, frame, clock, status, gas, outputNamespace, outputOwner, outputOffset, outputSize, refundBits]`.

Status, unused gas and the complete output slice retain their execution result (channel flag 71)
meaning. All slice fields keep their full 64-bit carriers; root identity can
therefore retain a large immutable-input view. `refundBits` is the raw
signed 64-bit frame refund counter on success and zero on failure. Applying a
transaction refund cap or settling fees is a separate operation.

Result 88 states that the journal has been settled. It does not claim that
output bytes, logs, environment, resource-demand coverage or either public
state root have already been authenticated.

## Definition 3. Success

`root_settle_success` receives execution result (channel flag 71) with literal status 0 and the actual
final journal head. It reads root cold-frame field 0x103 as
`[refundBits, 0, 0, 0]`, checks that its previous timestamp is below the result
clock, and preserves that value at the result clock. It emits settled result (channel flag 88) one
clock later with the same gas/output fields and that counter.

The clock increment cannot wrap. No account, storage, log or undo entry is
changed. Child refund merges have already happened through the ordinary
[parent-return protocol](Concrete-frames.md#definition-7-parent-resumption).

## Definition 4. Failure start and saved result (channel flag 87)

`root_settle_failure` receives execution result (channel flag 71) with status 1 or 2 and the actual final
journal head. The status is a canonical two-bit value in the receive port;
an affine guard admits exactly 1/2. The gas/output fields are preserved from
the owned result producer, which already supplies zero gas and an empty view
for fault. This stage does not recompute those opcode/native rules.

It sends the existing rollback cursor

`[9, run, clock, top, 0, frame]`

and a **saved failure result**

`[87, run, frame, status, gas, outputNamespace, outputOwner, outputOffset, outputSize]`.

No timed history is accessed at this start, so rollback can use the already
fresh root-result clock directly. There is no extra tick or per-status
rollback component. The saved result keeps the complete REVERT output/gas;
fault and REVERT share this physical body.

For each remaining entry, `revert_word` decrements the trail, reads the
actual owned undo triple, restores the corresponding KV word and clears the
three journal values at the current rollback clock, then advances that clock.
The cleared values retain that clock as their history timestamp, as specified
by the [zero-tail invariant](Concrete-journal-zero.md#zero-tail-invariant). `revert_done` requires
trail=mark=0 and emits

`[8, run, frame, completedClock, 0]`.

## Definition 5. Failure join and account cleanup

`root_settle_after_rollback` receives the saved failure result and that
actual completion 8 with identical run/frame and literal mark 0. It emits
settled result (channel flag 88) at the completed rollback clock with refundBits 0. Both receive
ports are required; a saved result alone cannot finish settlement.

Unique root-frame ownership and the single failure start bind this completion
to its owned undo loop. Children have different frame IDs. The join adds no
new Boolean equations, second journal scan or resource service.

The [account terminal](Concrete-trie-account-value.md) consumes the actual
postrollback account/lifecycle endpoints. Failure does **not** select an
unchanged initial state root. Sticky-touch cleanup can still remove an empty
account after rollback, while a funded account remains. Account terminals
need no root-success selector: their final-presence rule already derives the
world map from the settled raw values and lifecycle bits.

## Definition 6. Physical inputs and costs

Result 71's nine fields without its flag are
`[run, frame, clock, status, gas, outputNamespace, outputOwner, outputOffset, outputSize]`.

| Component | Scalar inputs | Additional fields |
|---|---:|---|
| `root_settle_success` |13| Result fields 0…8, refundBits 9, prior refund timestamp 10, journal top 11, previous frontier 12. Input 3 is unused because received status 0 is literal. |
| `root_settle_failure` |11| Result fields 0…8, journal top 9, previous frontier 10. |
| `root_settle_after_rollback` |9| Saved-result fields without channel flag 87 at 0…7, completed rollback clock 8. |

| Component | Boolean rows | Terms | Witness words | Sends | Receives |
|---|---:|---:|---:|---:|---:|
| `root_settle_success` |194|1089|15|2|3|
| `root_settle_failure` |66|453|12|2|2|
| `root_settle_after_rollback` |0|0|9|1|2|

The three definitions total 260 rows and 1542 terms; their largest tuple has
eleven words. The failure subprogram additionally uses one 64-row
`revert_done` and n `revert_word` visits of 644 rows each for n entries. Thus its full
rollback cost is 130+644n Boolean rows and n+3 visits, excluding root halt
transport and journal/resource declarations. Success uses one settlement
visit. Reading output bytes and authenticating the state trie are separate
costs.

## Definition 7. Refinement targets and execution evidence

Under the admission/ownership contract, an accepted closed settlement must
preserve the owned result's status/gas/output, retain state and its actual
refund on success, and apply the reverse owned undo sequence with zero refund
on failure. Every output/history boundary must match its actual producer.
Conversely an execution with the corresponding histories and sufficient clock
capacity has one success visit or an n+3-visit failure implementation.
These are statements for later refinement; no new proof is added here.

Temporary executions run actual STOP, shared fault or empty REVERT, root
transport, settlement and real undo components. They check repeated-key LIFO
restoration across account/storage/lifecycle words, zero-length journals,
refund timestamp/clock capacity, full output transport and exact root-token
multiplicity. Fifteen accepted cases and eighteen malformed cases cover these boundaries,
including the maximum gas-affordable identity view, an empty view at a huge
offset and full-length identity failure. The source contains no test/example
theorem or opaque state transition predicate.

The focused export is `ExportRootSettlement.lean`; the full exporter selection
is `root-settlement`. Temporary matrix/cost/witness evidence is kept under
`/tmp/evm-root-settlement-*`. Complete root admission, public claims and all
declaration closure remain live implementation obligations.
