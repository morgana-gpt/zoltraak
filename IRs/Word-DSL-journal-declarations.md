# Journal triple initialization and finalization

## Level and resource cells

This provider is a direct word-DSL source family. It supplies the endpoint
histories required by storage append and rollback components; it does not
execute storage reads/writes as separate service components. A journal index
has three EVM-word cells: header in namespace 8, saved key in 9, and saved
previous value in 10. Each EVM word has four 64-bit K limbs. Journal cells
use the run identifier as their resource owner.

One declaration row initializes all three cells to zero at timestamp zero
and consumes their three actual final histories at one common final
timestamp. The provider uses the same grouped `JournalProtocol.triple` ABI
as the append and rollback writers. Separate per-cell promises cannot stand
in for that writer invariant.

## Owned journal head

The head message is `[21, run, frontier, top]`. The frontier is the earliest
clock of a permitted next head observation; top is the next append index.
Append and rollback components own and transfer this head. Rollback may
suspend it while its cursor executes. The provider creates one initial head
with top zero and consumes one final head.

The root boundary record is
`[108, run, initial_frontier, final_frontier, final_top, capacity, final_clock]`.
Root admission supplies exactly one such record for a fresh run. The
provider does not prove run freshness from cell values or timestamps.

`declare_journal_head_anchor` consumes that record and the exact final head.
It checks initial frontier ≤ final frontier ≤ final clock and final top ≤
capacity. It then emits the initial head and the declaration demand
`[24, run, capacity, final_clock]`, using the same bound values. Thus the
head and row provider are authorized by one chain. No second external
row-demand record is required in the closed journal fragment.

Final clock is an authorized upper bound on both final cell timestamps and
the final head frontier. A caller can choose the actual execution completion
clock. No addition of one to that bound, or special overflow convention, is
required.

## Sorted rows and capacity

The row cursor is `[23, run, next_key, capacity, final_clock]`. The row
anchor consumes the demand and final cursor, and emits the initial cursor
with next key zero. A batch has one or sixteen indices.

Each batch checks that its first key is at least the incoming cursor, every
later key strictly exceeds its predecessor, every key is below capacity,
and each common final cell timestamp is at most final clock. Its outgoing
cursor is the last key plus one, without integer overflow. This permits a
sparse set of touched indices and prevents duplicate initialization.

The capacity and final-clock coordinates remain in every cursor message.
They cannot be privately changed between batches or independently chosen
for the head and rows. A positive-size batch strictly advances its cursor;
the row anchor needs its authorized demand to close the chain.

## Four source bodies

The family consists of the head anchor, row anchor, batch one, and batch
sixteen. A batch row has fourteen input K words: key, common timestamp,
and twelve final data limbs. With four context inputs, three checked
differences per row and one next cursor, a batch of n indices has 5 + 17n
primary words. The compiled counts are 22 for one and 277 for sixteen. The head anchor
uses nine primary words and the row anchor four. Arithmetic images are
20/245 for batches one/sixteen, 15 for the head anchor and zero for the
row anchor; the accompanying CSV also records resource images.

All three histories at an index use one actual final timestamp. The
declaration does not reset timestamps on reused cells, prove that arbitrary
promised final values are reachable, or authenticate the KV entries being
restored. Those obligations belong to the owned append/rollback writers,
their linked histories, and the storage authentication layer respectively.
The final head and history endpoints are jointly checked by the connected
program; they are not inferred from independent promises.

## Connected validation

Three complete WHIR proofs close the journal of actual storage-client
sequences: TSTORE → TLOAD → STOP, cold SLOAD → warm SLOAD → STOP, and sixteen
TSTOREs → STOP. Their only journal boundary is the authorized 108 record.
The head, declaration demands/cursors and all zero/final triple endpoints
are matched internally. Other control, stack, code, context and KV
initial/final boundaries remain explicit; this is not full-transaction
authentication.

Eleven fresh forged-state proof controls reject changed final row data or
times, a wrong final head, private capacity changes, missing authority,
and a duplicated batch index. Ten native invalid ordering/bound cases
also reject. Both batch sizes use the same explicit head/triple ABI.
No formal Lean equivalence theorem or performance improvement is claimed
from these executable correctness checks.
