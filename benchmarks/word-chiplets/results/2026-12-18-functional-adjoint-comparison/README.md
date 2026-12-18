# Paired direct functional-adjoint comparison

Preparing source coefficients directly from the existing chiplet functionals
reduces complete proving medians in this paired experiment. Few-large ADD/AND
falls from 339.68 to 281.67 ms; million ADD falls from 663.14 to 515.74 ms.
The local quadratic protocols and final opening are unchanged. This is a gain
against the prior dense-weight repeated-map coefficient preparation, not parity with the
older dyadic or RCS backends.

| Workload | Dense image-weight reference | Direct functional adjoint | Change |
|---|---:|---:|---:|
| 262,144 ADD + 262,144 AND, few large | 339.68 ms | 281.67 ms | −17.1% |
| 1,048,576 ADD | 663.14 ms | 515.74 ms | −22.2% |

These are complete prover times, including packing, commitment/OOD, local
chiplets, the entry resource receipt, coefficient preparation and WHIR opening.
Witness generation, key preparation, verification and file output are separate.
ADD is nonoverflowing 64-bit integer addition, with three source words per
record; this arithmetic batch is separate from EVM execution.

Complete verifier medians, with intentionally nonsuccinct verification:

| Workload | Reference | Direct adjoint |
|---|---:|---:|
| Few large | 123.66 ms | 79.57 ms |
| Million ADD | 294.88 ms | 162.28 ms |

One controller alternates requests between two attached, warmed prover
processes, with exactly one request active. Each has four native and four
Rayon workers, System allocation and a 24 GiB address-space cap. One warmup
and four fresh measured salts are used per runtime, with each occupying each
measured order position twice. Source frames, count vectors, entry receipt,
security parameters and proof statements match. Both children exit zero and
are reaped, including explicit cancellation cleanup.

## What changed

The reference is the checked map-loop runtime
`14fece9515081d3c776b71140f4c426b01efb9a0`. The candidate is
`6e76228a60c9d9e8301d9d367de0d2d4b3a33788`, whose
[direct adjoint](https://github.com/morgana-gpt/zoltraak/blob/6e76228a60c9d9e8301d9d367de0d2d4b3a33788/src/word_chiplets/repeated_adjoint.rs#L99-L274)
skips structurally zero affine rows before producing Phi weights, folds
constant-only rows through their exact live-range mass, and streams the
remaining weights through one reusable scratch buffer into the primary
coefficient array. General K coefficients stay outside Phi. No whole local
target, hidden Keccak midpoint, challenge or closing step is omitted.

The coefficient phase no longer builds every port's E-valued weight vector or
concatenates those vectors into a native copy. Scratch capacity is 65,536
bytes. Million ADD generates 4,194,306 weights and avoids 1,048,576 weights for
its literal-zero outgoing port. The required primary output still contains
3,145,729 E elements, with 50,331,664 bytes of logical capacity. The actual
K-valued chiplet input arrays are still materialized for their local proofs.
There is no grouping of nonzero source columns in this candidate.

Independent phase medians, milliseconds:

| Workload / runtime | Coefficient preparation | Opening |
|---|---:|---:|
| Few large / reference | 126.34 | 139.36 |
| Few large / direct adjoint | 57.41 | 142.32 |
| Million ADD / reference | 298.89 | 231.69 |
| Million ADD / direct adjoint | 154.07 | 224.50 |

Candidate coefficient detail: few-large weight generation 45.60 ms, transpose
5.49 ms and output allocation 6.28 ms; million ADD 104.17, 19.14 and 30.46 ms.
These are separately computed medians and do not sum to an outer median.
The opening remains a substantial cost. The [isolated quadratic comparison](https://github.com/morgana-gpt/zoltraak/blob/057a27f39def787876c51127cac4f39e4b16f933/docs/local-quadratic-comparison.md#L3-L39)
answers a different question; these coefficient gains are not a faster
quadratic kernel.

Peak process RSS, KiB, including key/witness generation, warmup, diagnostics
and false proofs:

| Workload | Reference | Candidate |
|---|---:|---:|
| Few large | 232,940 | 223,728 |
| Million ADD | 436,712 | 437,360 |

Thus bounded coefficient scratch does not establish a lower whole-prover peak:
the measured million-ADD peaks are essentially unchanged.

## Checks and reproduction

All 20 sampled valid complete proofs accept, four traced repeats preserve
bytes, ten actual false proofs reject and all 24 valid/diagnostic trailing-byte
controls reject. Every one of the 17 reference/candidate proof pairs is
byte-identical, including false proofs. All ten reference sample anchors match
the frozen initial repeated-map experiment.

Before timing, the candidate also reproduced all 60 retained large comparison
proofs, with 40 sampled positives, eight traced repeats and twenty actual false
proof rejections. [Their hashes](large-stream-comparison.json) and the separate
[complete backend gate](../2026-12-18-repeated-functional-adjoint-gate/README.md)
retain odd/zero counts, constant-only sources, paired-K bus rows, both Keccak
adapters, mode/key/arity controls and old comparator streams. Verifier-only
compilation passed; this is not a portable full-suite execution claim.

[Manifest](manifest.json), [summary](summary.json), [ranges](ranges.csv),
[mixed raw report](few_large.json) and [ADD raw report](million_add.json)
record the actual 92 Cargo artifacts for each runtime, exact commands,
source/input/proof hashes and all profiles. Per-cell min/median/max describes
four samples, not confidence intervals. Frozen libraries, executables and
proofs remain outside Git under `repeated-adjoint-paired-v1` and
`repeated-adjoint-large-gate-v1`. No backend default or full-EVM performance
claim follows from this two-workload experiment.
