# Cancelling identical memory-history pairs

## Definition 1. Memory-history record

A **memory-history record** is the nine-word tuple
`[1, namespace, owner, index, timestamp, value0, value1, value2, value3]`.
Each concrete component sends and receives finite lists of such records
alongside its other protocol tuples. The global permutation relation compares
the multisets of sent and received tuples, including the external boundary.

An **identical memory pair** consists of one sent record and one received
record with exactly the same normalized word expressions in every position.
The expressions agree for every frame; no runtime flag, visit count or
assumed memory value is used to establish equality.

## Definition 2. Cancellation and multiplicity

Write a component's sent and received multisets as L(w) and R(w), where w
is its committed frame. If both contain T(w), removing that occurrence from
both sides preserves the global multiset equality. This follows from
cancellation in the monoid of finite multisets. The same property holds
after summing over all component visits and adding external boundary tuples.

Cancellation removes matching multiplicities only. Two sent occurrences and
one received occurrence leave one sent occurrence. The remaining tuple order
is retained for witness coordinators.

The implementation matches literal tag 1, exact length nine and exact tuple
equality. It does not trim records, specialize witness conditions or remove
other protocols. In particular, journal-head flag 21, ordinary call receipts,
native canonical receipts and continuation tuples remain untouched.

## Definition 3. Witness-column projection

The [DSL lowering pass](../src/dsl/lower.rs) cancels these pairs after its
existing port normalization and before selecting physical witness columns.
It retains all constraint rows and the existing bit/native view choice.
Columns used only by the cancelled records can then disappear through the
ordinary column-selection mechanism. Constraint and surviving-port indices
are remapped to the remaining columns.

Projection preserves every constraint and remaining tuple value. Conversely,
a projected frame can be extended arbitrarily in removed columns: those
columns occur only in identical pairs whose contributions cancel. Authored
box blocks remain retained by the existing layout rules. Runtime input and
output signatures, component IDs and call instructions are unchanged.

## Definition 4. Measured library change

The baseline is commit `9f97f4478be0b6b1fbe75e6a0f6ea42e92316092` and the
retained finalization export, with 897 components. Twenty-two components
contain one cancelled pair each. The former journal-head pair in
`call_entry_plain` is outside this optimization and remains unchanged.

| Family | IDs affected | Witness words before → after, each | Port words before → after, each |
| --- | ---: | ---: | ---: |
| Compact-path single-buffer lengths 1 and 2 | 2 | 28 → 24 | 83 → 65 |
| Storage leaf-value single buffer | 1 | 33 → 28 | 111 → 93 |
| Account leaf decoder alignments 0–16 | 17 | 64 → 59 | 232 → 214 |
| Account leaf decoder alignments 17–18 | 2 | 64 → 60 | 232 → 214 |

The static change removes 396 port words and 106 witness words across the
library. The summed frame sizes are 42,664 → 42,558 words, and summed port
sizes are 98,552 → 98,156 words. Boolean rows remain 945,343 and Boolean
terms remain 5,454,371. Component IDs and tuple-width bounds remain unchanged.
These absolute totals precede the separate packed-u32 change; the deltas
above describe only memory-pair cancellation.

| Retained message recipe | Visits | Witness words | Port words | Boolean rows | Boolean terms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Success | 445 | 15,044 → 15,014 | 31,748 → 31,640 | 293,541 | 1,813,697 |
| Child revert | 294 | 9,722 → 9,707 | 20,466 → 20,412 | 211,219 | 1,347,472 |

## Definition 5. Matrix and closure validation

Every one of the 897 compiled components was compared against the original
component after only the specified pair removal and unused-column
projection. The entire resulting component descriptions match exactly.
All components outside the twenty-two listed cases, including both native
components and `call_entry_plain`, are byte-identical.

Both retained admitted-message recipes regenerate valid witnesses under the
new layout. Their claims, component visits, constraint counts and reports
match, apart from the stated witness/port costs; their frames are exactly
the original frames with the specified columns removed.

The existing node preimages in those recipes were also passed through the
ordinary standalone coordinators: nineteen node-parser closures and ten
leaf-decoder closures validate. Their reports are identical and their frames
match the same projection. The existing trie routers already cancel equal
memory records before applying history updates, so no coordinator change is
needed. No cryptographic proof or proof-time claim is part of this pass.
