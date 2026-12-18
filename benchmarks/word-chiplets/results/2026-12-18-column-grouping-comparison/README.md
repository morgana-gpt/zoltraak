# Paired compatible ADD column grouping

Compatible ADD column grouping reduces all four complete-prover medians in
this experiment. The changes are modest: 1.3–6.0%. It changes exact public
coefficient preparation, with the same local quadratic protocols and closing.
The reference already uses bounded row streaming; this change does not remove
another dense image-weight allocation.

| Workload | Row-stream reference, ms | Grouped adjoint, ms | Median change |
| --- | ---: | ---: | ---: |
| ADD/AND: few large | 278.31 | 274.66 | -1.3% |
| ADD/AND: many small | 276.83 | 265.64 | -4.0% |
| ADD/AND: skewed | 281.89 | 265.10 | -6.0% |
| 1,048,576 ADD | 510.75 | 492.29 | -3.6% |

Each cell has four measured salts after one warmup, with two attached warmed
processes and alternating runtime order. The candidate is faster in 15 of the
16 matched measured salts; few-large salt 3 is 0.48 ms slower. Min/max ranges
overlap for few-large, many-small and million ADD. The skewed ranges are
281.34–282.93 ms versus 259.81–267.10 ms. These are descriptive sample ranges,
not confidence intervals or an architecture-wide performance guarantee.

All timings include packing, commitment/OOD, local chiplets, the fixed public
nonce receipt, coefficient preparation and WHIR opening. Witness generation,
key preparation, verification and file writes are separate. ADD means
nonoverflowing 64-bit integer addition with three source words. The mixed
workloads each have 262,144 ADD and 262,144 AND visits and differ only in their
public component-count distributions. This is not EVM opcode execution.

Verification remains deliberately nonsuccinct:

| Workload | Reference verification, ms | Grouped verification, ms |
| --- | ---: | ---: |
| ADD/AND: few large | 79.32 | 69.84 |
| ADD/AND: many small | 84.87 | 77.04 |
| ADD/AND: skewed | 79.50 | 70.18 |
| 1,048,576 ADD | 161.11 | 139.29 |

## Interpretation for load balancing

Homogeneous ADD is a parity control, not the reason to prefer a new layout.
The target is comparable amortized proving cost while pooling work across
source components, versus the alternative of keeping large components visited
well above 64 times. The present “many-small” fixture still has 2,048 visits per
component; its skewed tail has 516 or 517. Neither exercises genuinely cold
1–64-visit components. This experiment validates the coefficient optimization,
not that broader load-balancing objective.

The 121.27 ms million-ADD coefficient stage is a current serial contraction,
including Phi evaluation and output allocation, not just table transfer. The
[streaming loop](https://github.com/morgana-gpt/zoltraak/blob/376a3ce902e8df2a223516717d11df25ca85b7fc/src/word_chiplets/repeated_adjoint.rs#L121-L171)
does not use the harness's four workers. Both runtimes above also use the same
preliminary dense product sumcheck before PCS. That differs from the older
factored opening route; this complete-prover result is not an optimized
projection for replacing that route. Matching the opening, parallelizing the
contraction and measuring cold-occupancy scaling remain separate work. Merely
having the same Big-O, or subtracting whole measured phases, does not establish
practical amortized parity.

## Exact change and work counts

The reference is frozen `6e76228a60c9d9e8301d9d367de0d2d4b3a33788`; the
candidate is frozen `376a3ce902e8df2a223516717d11df25ca85b7fc`. Both use the
same actual field, transcript, verifier and parallel libraries, native CPU
settings, four native/four Rayon workers, System allocation and a 24 GiB
address-space cap per child. Their feature sets match. One request is active
at a time; all attached children exit zero and are explicitly reaped.

For the matched source, image rows are [a, b, sum, 0, a XOR b XOR sum]. All
five port functionals share their full point, Phi map and outer batch beta.
GF(2) additivity combines each primary column's two input scales before Phi.
For example, its coefficient becomes beta·Phi((alpha_a + alpha_residual)·e(t)).
The whole local target remains unchanged. General K coefficients and outer
batches are not moved through Phi.

The [helper](https://github.com/morgana-gpt/zoltraak/blob/376a3ce902e8df2a223516717d11df25ca85b7fc/src/word_chiplets/bit_bridge.rs#L144-L163)
updates both input scales and all 64 cached coefficients. The
[ADD-only planner](https://github.com/morgana-gpt/zoltraak/blob/376a3ce902e8df2a223516717d11df25ca85b7fc/src/word_chiplets/repeated_column_groups.rs#L24-L141)
requires identical kernels/batches and unit columns, reuses equal signatures
and selects only when weight functions decrease. Its 4,096-nonzero budget is
an optimization refusal, not a validity restriction. Other cases retain the
existing row stream. Each original affine constant is charged once before
grouping.

Million ADD generates 3,145,730 weights instead of 4,194,306, and scatters
3,145,730 values instead of 6,291,458; both counts include the same two entry
contributions. Scratch remains 65,536 bytes. The primary output capacity
remains 50,331,664 bytes. The reported peak owned grouping-plan payload is
32,784 bytes in this workload; it excludes allocator overhead and process RSS.
No witness words, chiplet invocations, targets, challenges or key fields are
removed.

Independent phase medians, milliseconds:

| Workload | Reference coefficients | Grouped coefficients | Reference opening | Grouped opening |
| --- | ---: | ---: | ---: | ---: |
| ADD/AND: few large | 56.69 | 48.34 | 141.91 | 142.94 |
| ADD/AND: many small | 56.61 | 48.03 | 132.02 | 129.03 |
| ADD/AND: skewed | 57.71 | 48.41 | 141.93 | 137.16 |
| 1,048,576 ADD | 153.14 | 121.27 | 222.65 | 229.46 |

Million-ADD weight generation falls 103.89 → 77.60 ms and transpose falls
18.63 → 9.81 ms. Opening and other phases also move, so the complete-prover
difference is not obtained by adding independent stage medians. The same
closing remains a substantial cost. These results do not establish parity
with earlier Rs64/factored backends and do not replace their measurements.

Peak process RSS, KiB, including preparation, diagnostics and false proofs:

| Workload | Reference | Candidate |
| --- | ---: | ---: |
| ADD/AND: few large | 223,928 | 224,456 |
| ADD/AND: many small | 218,728 | 219,412 |
| ADD/AND: skewed | 222,092 | 220,128 |
| 1,048,576 ADD | 437,244 | 436,572 |

The peaks are close; there is no claimed whole-prover memory reduction.

## Checks, header connection and reproduction

All 40 sampled valid proofs accept, eight traced repeats preserve bytes and
22 actual generated false proofs reject. All 35 paired stream comparisons
are byte-identical, including false proofs. The 20 reference sample anchors
also match the retained original repeated-map experiment, and all 48
positive/diagnostic trailing-byte controls reject.

Before timing, the [separate grouping gate](../2026-12-18-column-grouping-gate/README.md)
passed the native/portable independent coefficient/constant and functional-state
oracles, all existing complete controls and retained backend streams, plus
verifier-only compilation. Root independently reviewed the source and caught
two oracle-only fixture errors before their corrected successful runs.

The grouped runtime additionally accepts the actual [415-source header](../../../../IRs/Word-DSL-header-catalogue.md)
and rejects all its 24 actual false proofs. Its named rows, boundary and
153,784-byte repeated-mode proof remain byte-identical to the row-stream
runtime. The [header validation](header-415-validation.json) records exact
driver/library provenance; this is a correctness gate, not a header timing.

[Summary and paired per-salt differences](summary.json), [ranges](ranges.csv),
[homogeneous manifest](homogeneous-manifest.json),
[fragmented manifest](fragmented-manifest.json) and the four raw reports retain
all profiles, exact compiler commands, library/input/proof hashes and child
exit/RSS records. The two consecutive controller launches use the same
published driver source and frozen runtimes; the second covers fragmented
visitation to check per-block metadata overhead. The driver is
[repeated_adjoint_compare_run.py](../../repeated_adjoint_compare_run.py).
Frozen executables/proofs remain outside Git under `column-groups-paired-v1`,
`column-groups-fragmented-paired-v1` and `column-groups-header-415-v1`.
No backend default, verifier-succinctness or full-transaction claim follows.
