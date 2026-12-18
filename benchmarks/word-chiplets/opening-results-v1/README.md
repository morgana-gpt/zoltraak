# Final word-opening phases and one allocation experiment

The final-opening stage contains substantial table preparation and a quadratic
word sumcheck in addition to WHIR. The empty-ring compatibility path is small.
Preallocating exact table capacity reduces allocated memory, but this experiment
does not establish a consistent proving-time improvement.

This report ends the bounded prover investigation. Work continues on the
canonical scalar compiler and EVM-family migration.

## Scope and validation

These are complete proofs of the existing mock FieldMul64, And64 and integer
addition families, adapted to the canonical single-Add primitive. They are not
EVM executions or production witness-generation benchmarks. There are 768
registered source components and three active components. Each Add record
commits its actual final carry and uses the public affine residual
`a XOR b XOR sum` for incoming carry zero.

The large equal case visits each family 65,536 times, for 196,608 invocations.
It commits 655,360 words, including the final carry carriers, and its product
sumcheck and PCS domains both have 2²⁰ words. Dominant-family controls preserve
196,608 total invocations but change the family proportions. A smaller equal
case uses 4,096 visits per family.

Both experiments use System allocation, four native workers and four Rayon
workers, fixed and observed, one warm-up and five fresh-input measured rounds
per case. Every complete proof verifies. Instrumentation preserves all 30
saved proof streams byte for byte; exact-capacity allocation independently
preserves all 30 streams. Separate diagnostic proofs also match their measured
round-one streams. Each experiment executes 64 verified full proofs, including
its two diagnostic passes per runtime. Verification and fixture generation are
outside the proving timer. No coordinated build or benchmark ran concurrently.

## What was inside the final stage

The [profile fields](https://github.com/morgana-gpt/zoltraak/blob/c8e203e272967a6be9d7ff8adbe8e0db99117c60/src/word_chiplets/word_opening.rs#L66-L86)
separate F128 table preparation, the word-product sumcheck, PCS claim
preparation, the PCS call, and remaining cleanup. Destruction of PCS-owned
stack and codeword data occurs inside the PCS call and stays in its timer.

Before the allocation change, the equal mock's five-round medians were:

| Phase | Milliseconds |
| --- | ---: |
| Sumcheck table preparation | 20.10 |
| Quadratic word-product sumcheck | 13.49 |
| PCS claim preparation | 0.004 |
| PCS opening | 36.90 |
| Cleanup | 3.85 |
| Complete final-opening stage | 75.45 |
| Complete prover | 130.43 |

Medians of individual phases do not necessarily sum to the median total.
The preparation cost is not hidden field conversion:
[F128::from_limbs](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/primitives/src/field/gf2_64x2.rs#L65-L73)
and [From<F64>](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/primitives/src/field/gf2_64x2.rs#L209-L213)
are two-u64 struct construction.

## Empty-ring compatibility and WHIR

With no ring claims, the pinned helper skips ring preparation and projection,
but still performs the batching grind, samples 16 compatibility scalars and
builds the unused coordinate weights. These calls are visible in the
[pinned helper](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/pcs/src/stack_open.rs#L165-L200).
Sampling and grinding remain part of the current proof format.

In a separate equal-case diagnostic pass, the complete PCS call took 33.37 ms:

| Disjoint span group | Milliseconds |
| --- | ---: |
| Empty-ring compatibility, including batching grind | 0.63 |
| Initial basis | 0.04 |
| Fold rounds, including lane projection | 6.40 |
| Subsequent commitments, including NTT | 6.78 |
| Merkle opening spans | 5.22 |
| Induce and glue | 1.09 |
| Lane/lift setup | 0.12 |
| Final level, including its query work and tail | 3.66 |
| PCS parent work outside those spans | 9.44 |

Parent work includes required challenge/grinding and setup; this trace does not
isolate every grind individually. The field-dominant diagnostic puts its entire
empty-ring path at 1.51 ms of 35.14 ms PCS. The residual sumcheck tail itself is
below 0.01 ms in these diagnostics. They are separate traced executions, not
the timing medians above. The evidence does not support a large compatibility
overhead or a missing ring-sumcheck optimization.

## Exact-capacity allocation

Previously each table collected 655,360 elements and then resized to 2²⁰. Its
capacity grew to 1,310,720 elements, so the two F128 tables retained 40 MiB.
The [allocation-only change](https://github.com/morgana-gpt/zoltraak/blob/c8e203e272967a6be9d7ff8adbe8e0db99117c60/src/word_chiplets/word_opening.rs#L145-L163)
reserves the final domain size before extending and padding. It leaves table
values, arithmetic, transcript and cleanup order unchanged.

| Large case | Table capacity before | After | Complete prover before | After |
| --- | ---: | ---: | ---: | ---: |
| Equal | 40 MiB | 32 MiB | 130.43 ms | 125.75 ms |
| Field dominant | 36.75 MiB | 32 MiB | 124.42 ms | 127.07 ms |
| And dominant | 36.75 MiB | 32 MiB | 152.10 ms | 158.54 ms |
| Add dominant | 46.5 MiB | 32 MiB | 176.69 ms | 176.22 ms |

Large-case table preparation remains about 19–21 ms; the equal case is
20.10 → 20.54 ms. The smaller equal control improves table preparation from
0.374 to 0.089 ms, but that does not establish a large-workload speed gain.
Allocated table capacity is lower and predictable. These figures are table
payload capacities, not whole-process RSS or total PCS workspace.

## Reproducibility

Instrumentation compares source 5be60dae17478b56b29c064a856acecf682fd7c9 with
b9de9dad661bee764433f9824ca174b45756ddb4. Allocation compares b9de9dad with
2df23dd74a6a08b5b5e47a4b8475651db0967917. All use the same seven-tag,
six-family canonical registry and proof format. The driver and runner freeze
actual Cargo-reported libraries, including proc macros, and record every hash,
compiler command, CPU description, worker count and 24 GiB address-space cap.

The `instrumentation/` and `allocation/` directories contain raw before/after
reports, exact manifests and proof-hash comparisons. Allocation also includes
CSV summaries. The shared-server artifact directories are
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/final-opening-phases-v1`
and `final-opening-exact-capacity-v1` under the same parent. Full proof streams
and frozen runtime binaries remain there rather than in Git.
