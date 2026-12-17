# Reusing cleared undo slots

This changes the concrete journal representation inside the finite PermCS
components. An undo entry still records one previous KV value. Execution,
CALL/CREATE checkpoints, gas, account/storage effects and output protocols use
their existing interfaces. No journal read/write service or component ID is
added.

## Journal entry

For one admitted run r and index j, the journal has three word-valued history
cells: namespace 8 stores an undo header, namespace 9 its KV key, and namespace
10 the previous KV value. Each value has four low-first 64-bit limbs. The
header encodes the KV owner, namespace and generation. All three cells at one
index have a common last timestamp.

[Coupled declarations](Concrete-storage.md#coupled-journal-declarations)
initialize each declared triple to zero at timestamp zero. Their closing
records retain the actual final values and timestamps; live entries below the
final head are allowed to remain nonzero. Declaration capacity must cover every
visited index, including an index that was subsequently popped.

## Logical head

The **logical head** H is the next append index. During execution it is owned
by `[21, run, frontier, H]`. Its [clock frontier](Concrete-journal-frontier.md) authenticates
the current head and checkpoint observations. During rollback, that token is withheld and the owned cursor
`[9, run, clock, H, mark, frame]` carries the logical head. The completed
rollback join restores the execution token at mark. Root settlement can retire
head ownership instead of resuming execution.

The head increases during appends and decreases during rollback. It is not a
globally monotone counter. Successful child return preserves the current head
and its live entries for possible ancestor rollback.

## Zero-tail invariant

For each declared journal index j ≥ H, all three current journal values are
zero. Their timestamps are genuine history timestamps and need not be zero.
The common timestamp of the three cells at each index is also preserved.

Root admission starts at H = 0 and declarations establish the invariant.
Every active append writes a contiguous part of the unused suffix, starting
at H. Every pop clears the one index removed from the live prefix. Other
stores, frame data, original storage, log metadata and sticky lifecycle state
are outside this journal representation change.

## Append transition

An active append consumes the three literal-zero journal values at its actual
index and previous timestamp. It writes the computed undo header, key and
previous KV value at the current operation clock. The checked head advances
by the number of active entries. Existing overflow, timestamp and compacted
index constraints remain in place.

Inactive entries send and receive exactly the same zero-valued tuple at the
same supplied timestamp. Such a cancelling pair does not authenticate a
stored zero and makes no history transition. The invariant justifies the
literal-zero receive of an active append; it is not inferred from an inactive
pair.

The former previous-journal-value input slots remain in every raw kernel ABI.
They are ignored and pruned from physical frames. They are not pinned to zero
with new Boolean guards. Actual previous timestamps stay live, including when
a slot is reused after a rollback.

## Rollback transition

At H > mark, rollback reads the actual triple at j = H − 1 and the current KV
word. It restores that KV word from the triple, then sends zero values for all
three journal cells at the same current rollback clock. Its cursor advances
to H − 1 and the next clock. Clearing adds no access, visit or clock tick.

The previous header, key and value are still authenticated and used for KV
restoration. Only the outgoing journal values change. The timestamps are
advanced, not reset. A later append therefore consumes zero values at the
actual timestamp of the pop.

## Observable simulation obligation

This statement requires the [ordered head/timeline refinement](Concrete-journal-frontier.md#refinement-statement-and-argument).
The former unversioned head interface did not establish that premise.


Compare two auxiliary journal representations at the same logical head H:
they agree on the live triples below H, KV state, other resources, control and
clocks; their unused suffixes may differ. The new representation additionally
has a zero unused suffix.

An append overwrites the same unused indices with the same undo records and
performs the same KV effects. A pop reads an agreeing live record, restores
the same KV word and removes that index from the live prefix. Keeping the old
triple or clearing it then differs only outside the new live prefix. Thus the
required refinement statement is that both representations simulate the same
observable execution, with the same append/pop sequence and clocks, under
exclusive ownership of the initialized journal protocol. The zero-tail and
common-timestamp properties must be preserved by that simulation. This is a
stated obligation, not a newly proved Lean theorem or a claim of full EVM
refinement.

## Component and witness scope

The change covers 39 general append components in `StorageOpcodes`,
`PersistentStore`, `AccountOpcodes`, `SelfDestruct`, `CallResolution`,
`CallEntry`, `LogOpcodes`, `CreationPrecheck`, `CreationEntry`,
`CreationReturn` and `RootCreationReturn`, plus the existing `revert_word`.
The five root fresh-append components in `RootCallEffects` and
`RootCreationEntry` already consume zero journal values. Their ports do not
change. Coupled declarations, checkpoint/return joins and root settlement
retain their interfaces.

The zero-value specialization preserves raw input arities, names, IDs, calls,
timestamp selectors and tuple shapes. The separate [frontier repair](Concrete-journal-frontier.md)
appends one explicit scalar to head receivers and adds one head packet field. The focused exporter is `ExportJournalZero.lean`; it selects
exactly the 39 append components and rollback. For the zero-value specialization alone, Boolean circuits, guards and call
descriptions match the frozen export as JSON values; only journal ports change.
The separate frontier export includes its new comparison guards and exact ABI additions.

The maintained message-plan producer invokes kernels with their existing
input vectors. It has no separate journal interpreter. Explicit plans and
closing declaration records must be regenerated so popped indices close with
zero values. A witness producer tracking actual sends obtains the cleared
values directly; it must retain their real timestamps. Account, auxiliary and
public-output coordinators keep their interfaces and consume the resulting
actual KV endpoints.

## Measured matrix change

The bounded port-specialization measurement matched every original component
against its compiled matrix costs. The later authoritative focused Lean export
and complete resource executions are recorded with the implementation handoff.
The raw input arity is unchanged; physical witness words shrink because the
reserved old values and redundant selectors disappear.

| SELFDESTRUCT conformation | Rows before | Rows after | Frame words before | Frame words after |
|---|---:|---:|---:|---:|
| Self beneficiary | 4,572 | 3,292 | 136 | 80 |
| Distinct transfer | 8,556 | 6,764 | 233 | 145 |
| Zero-balance touch | 5,449 | 3,913 | 161 | 101 |
| Positive-wrap touch | 8,616 | 6,568 | 235 | 143 |

Across the 39 append definitions, the measured change removes 17,472 Boolean
rows, 80,979 Boolean terms and 1,221 physical witness words. Port field counts
and widths are unchanged. Rollback remains 644 rows and 35 words while its
port bit coefficients decrease by 768. All four SELFDESTRUCT definitions fit
below 8,192 rows; a whole-program output-axis reduction also requires every
other component and port span to fit that bound.

## Executed composition evidence

The authoritative focused Lean export contains exactly 40 definitions. An overlay
onto the retained 855-definition Lean export preserves its names and order and
checks equality of every non-port field, including circuits, zero guards, calls
and returns. The compiled catalogue links the current 42 Rust definitions, for
897 physical IDs. This is a focused authoritative export with an explicitly
checked overlay, rather than a new full native export of the entire library.

Actual matrix executions cover all 39 append definitions, including compacted
active writes, inactive pairs and completed-next-undefined conformations. The
reserved journal-value inputs comprise 948 raw scalar slots across these
signatures. Replacing them by unrelated nonzero values leaves outputs and ports
identical. The executions retain the real prior timestamps. Conditional-interface
closure checks match the journal declarations or explicit incoming histories;
other resources remain the stated fragment interface. A mutated incoming or
closing journal value fails padded permutation closure. These fragment checks
are separate from the complete admitted-message checks below.

| Complete admitted message | Visits | Boolean rows | Boolean terms | Native Keccak visits |
|---|---:|---:|---:|---:|
| Retained nested success | 445 | 292,773 | 1,809,600 | 17 |
| Retained nested revert | 294 | 210,451 | 1,343,375 | 11 |
| Two child reverts with slot reuse | 344 | 292,029 | 1,908,523 | 11 |

Each message closes the typed literal admission, auxiliary histories, paired
account/storage roots, code manifests, allocator and fixed public output.
No raw journal or other private protocol endpoint is accepted as its public
boundary. The two retained messages have the same independent claims as before;
each saves 768 executed Boolean rows and 96 frame words. Their visit counts and
port field counts are unchanged. Native Keccak work is reported separately;
Boolean rows alone do not describe the complete proving workload.

In the third message, ordinary parent bytecode calls the same child twice. Each
child performs SSTORE, a memory write and LOG0, then actually executes REVERT.
The parent receives both failures and returns bytes `ab00`. Storage, balances and
world roots remain unchanged, the final log count is zero, and remaining gas is
973,017 from an initial 1,000,000. Journal entry zero remains live for parent-scope
account warmth. Entries 1–5 are popped and reused: their first pop timestamps are
46, 45, 44, 43, 42, and their second pop timestamps are 76, 75, 74, 73, 72.
All three values at each popped index are zero with the common actual timestamp.

Three full-boundary mutations reject while their substituted components remain
locally valid: resetting a reused prior timestamp to zero, closing a popped slot
with its former value, and substituting the current KV value restored by a pop.
These failures exercise history linkage rather than adding Boolean checks for
unused hints.

The changed Lean dependency build passes. All 40 compiled cost records match
the prior bounded measurement. With the decomposed hash kernels used by this
validation catalogue, the largest component output span is 6,946, fitting a
power-of-two axis of 8,192. This is a layout measurement, not a new backend proof
or an overall speedup claim. The stated simulation and ownership obligations
remain unproved.
