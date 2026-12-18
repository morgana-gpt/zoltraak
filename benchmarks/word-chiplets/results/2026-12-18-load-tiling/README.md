# Mock component distribution and public tiling

The dense chiplet prover is largely insensitive to the tested source component visit distributions. Public tiling is a small prover cost in this baseline. Two substantial implementation costs remain: dense terminal field-weight generation on the prover, and repeated Frobenius-term contraction across public source tiles on the verifier.

The [follow-up comparison](../2026-12-18-native-weights/README.md) measures native terminal weights and a separate affine-constant pass on the same matrix, preserving all 22 retained full round-one proofs byte for byte. The numbers in this baseline report remain unchanged.

These are complete proofs of mock FieldMul64, And64 and Add64 programs, including the primary witness commitment, chiplet checks, matrix/tiling binding, final sumcheck, WHIR opening and successful verification. They are not EVM throughput measurements or a comparison with the old R1CS backend.

## Frozen implementation and execution

- Runtime source: `4d8d203b93f6bf576067d5ad525e38edb05df262`.
- Driver source: `6b21c70a1f637ffc6af563392b267c8ef778c852`.
- AMD EPYC 7443P, 24 physical cores / 48 logical CPUs. System allocator; four native parallel workers and `RAYON_NUM_THREADS=4`. Both observed counts were four.
- One full-proof warmup per fixture, then three measured proofs. Witness salt changes each round, outside proving time. Each round has identical family-global logical inputs across source partitions; checksums validate that match. Fixture order rotates each proof round.
- Each tiling diagnostic has one warmup plus 15 measured repetitions. Those diagnostics use fixed inputs and include output allocation; output release is reported separately in the raw samples.
- The outer wall clock around `prove_profiled` is the authoritative prover measurement. Its internal total omits return-scope releases. Verification has its own wall clock.
- Twenty-two fixtures: 12,288 and 196,608 relation invocations, each with three committed words, hence 36,864 and 589,824 primary words. Every proof has one invocation per source visit. Source partition changes preserve family totals, the number of live matrix applications, and the primary word count.
- All 88 full valid proofs accepted: 22 warmups and 66 measured proofs. Three actual proofs with changed result words, one per family in the first 12,288-invocation fixture, were rejected.

The first automatic run is excluded because it could overlap a separate agent's native DSL validation. Every number below comes from the clean rerun, 2026-12-18 00:17:07–00:17:44 UTC, after that validation finished. Root and the other agents held native checks and timed runs during this interval. The frozen executable was reused, without a runtime rebuild. Build and clean-run manifests record exact hashes and commands; the execution had a 24 GiB address-space limit, not a measured peak-memory result.

## Source distribution

Each normal fixture declares 768 source components, 256 per family. All source components in a family have the same three-word input layout and map. `few_big` uses one active component per family; `balanced` uses 16; `many_tiny` uses all 256. `skewed` assigns seven eighths of each family's visits to its first component and the remainder across 128 components. The extra-unvisited control appends 3,072 zero-count source components, bringing the declared count to 3,840 without adding primary words or dense invocations.

Every source map includes the nonunit field-affine expression a = (1 << 63) · raw_a + 7, plus b and the correct result. Thus the matrix diagnostic includes actual F64 multiplication. Addition is one 64-bit limb with incoming carry fixed to zero and modular exit; its fourth image port is constant zero. The first-tiling primary footprint is exactly three words per source visit; the dense addition family has four image ports.

The logical stream uses a family-global invocation index independent of component partition. Repartitioning changes public tile descriptors and physical layouts; it does not change that round's logical records.

## Complete proof results

At 196,608 invocations, the equal mix has 65,536 calls per family, with 100% occupancy in each active dense family. The primary payload is 4.5 MiB, live images are 5 MiB, and padded images add only 408 bytes for the fourteen unused registry signatures. Times are milliseconds, medians of three complete proofs. The prover range shows all three measurements.

| Distribution | Active / declared sources | Primary tiles | Prover median [min, max] | Verifier | Fused M + gather |
|---|---:|---:|---:|---:|---:|
| Few big | 3 / 768 | 6 | 369.90 [363.78, 372.27] | 6.14 | 2.45 |
| Balanced | 48 / 768 | 96 | 372.86 [347.24, 379.22] | 17.29 | 2.89 |
| Many tiny | 768 / 768 | 1,536 | 372.38 [370.70, 378.31] | 290.40 | 2.93 |
| Skewed | 387 / 768 | 786 | 364.08 [354.01, 379.41] | 173.83 | 2.91 |
| Balanced + 3,072 unvisited | 48 / 3,840 | 96 | 376.58 [371.40, 390.89] | 17.79 | 2.66 |

Equal-mix prover medians differ by about 2.4% across the four source distributions. This run does not establish a measurable source visit imbalance penalty. Secondary tiling pools visits from all source components into the same three dense chiplet protocols. The five-times-larger declared source set adds layout/key work, while leaving active tiles and dense occupancy unchanged. Three repetitions are insufficient to assign statistical significance to small differences or separate all grinding variance.

The verifier's descriptor scaling is significant. At the smaller 12,288-invocation size, its corresponding equal-mix medians are 5.06 / 16.20 / 289.25 / 172.91 ms. Keeping the source tile count fixed while multiplying visits by sixteen changes these values little. This identifies a public descriptor cost, rather than a dependence on every visit or poor chiplet batch occupancy.

The And-dominant composition repeats all four source distributions, with exactly the same family totals within this composition:

| Distribution | Primary tiles | Prover | Verifier | Fused M + gather |
|---|---:|---:|---:|---:|
| Few big | 14 | 295.77 | 7.12 | 3.06 |
| Balanced | 224 | 299.98 | 42.34 | 3.78 |
| Many tiny | 3,584 | 302.67 | 843.04 | 4.02 |
| Skewed | 1,812 | 292.96 | 485.33 | 3.80 |

Here the dominant And family has 172,032 live / 262,144 padded invocations (65.625% occupancy), and each other family has 12,288 / 16,384 (75%). These padding ratios are identical across the four source distributions. Prover medians again remain close, while verifier work increases with the public tiles.

## Family skew and current prover bottleneck

These controls preserve 196,608 total invocations and 589,824 primary words. They deliberately change intrinsic chiplet work and padding, so their time differences are not source load-balancing losses. The dominant family gets seven eighths of all invocations; each other family gets one sixteenth.

| Composition, few-big sources | Field / And / Add live | Prover | Field / And / Add local checks | Batching + transpose | Final sumcheck + PCS |
|---|---:|---:|---:|---:|---:|
| Equal | 65,536 / 65,536 / 65,536 | 369.90 | 1.64 / 5.19 / 5.41 | 245.99 | 92.23 |
| Field dominant | 172,032 / 12,288 / 12,288 | 983.49 | 6.91 / 2.16 / 2.25 | 849.48 | 98.66 |
| And dominant | 12,288 / 172,032 / 12,288 | 295.77 | 0.66 / 16.33 / 2.41 | 161.91 | 95.13 |
| Add dominant | 12,288 / 12,288 / 172,032 | 324.75 | 0.60 / 2.10 / 19.67 | 197.07 | 76.30 |

The batching stage includes constructing dense terminal weights, family batching and the matrix/tiling adjoint; it is not just copying the witness. The frozen [field claim weight routine](https://github.com/morgana-gpt/zoltraak/blob/4d8d203b93f6bf576067d5ad525e38edb05df262/src/word_chiplets/rs64_field.rs#L41-L57) recomputes an equality product over all address bits separately at every dense index. [FamilyClaim::dense](https://github.com/morgana-gpt/zoltraak/blob/4d8d203b93f6bf576067d5ad525e38edb05df262/src/word_chiplets/protocol.rs#L157-L193) repeats this for all three field ports. That is avoidable O(3 N log N) scalar arithmetic. Generate one native equality table in O(N), then scale its three port outputs. This frozen baseline includes the inefficient routine; subsequent runtime fixes require a separate measurement.

The equal few-big internal phase medians are: layout 0.11, packing 1.79, fused matrix/gather 2.45, commitment/OOD 11.43, local families 12.24 combined, batching/transpose 245.99, and final sumcheck/PCS 92.23 ms. Medians of separate phases do not necessarily add to the median total. Median outer return cleanup is 0.07 ms here; Add-dominant cleanup is 4.49 ms and is included in its 324.75 ms outer result.

## Primary and secondary tiling measured separately

The production [matrix/materialization loop](https://github.com/morgana-gpt/zoltraak/blob/4d8d203b93f6bf576067d5ad525e38edb05df262/src/word_chiplets/dyadic.rs#L128-L153) already fuses matrix evaluation with secondary gathering: each row is evaluated directly into its final dense chiplet slot. It does not allocate a complete intermediate image table. That loop is sequential in this baseline.

The following isolated medians are from 15 warmed repetitions at the 196,608-invocation equal mix. Output allocation is included, final output release is separate. `Secondary descriptors` is a checked diagnostic replica of the public secondary plan, excluding primary layout and matrix validation; `Full layout` is the actual production compiler and includes both.

| Distribution | Primary layout | Secondary descriptors | Full layout | Primary pack | M only | Gather only | Fused M + gather | Unfused M then gather |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Few big | 0.060 | 0.021 | 0.102 | 3.716 | 1.805 | 0.402 | 2.256 | 4.961 |
| Many tiny | 0.225 | 0.034 | 0.290 | 3.786 | 1.946 | 0.456 | 2.322 | 5.184 |
| Skewed | 0.148 | 0.028 | 0.198 | 3.723 | 1.604 | 0.640 | 2.284 | 4.670 |
| Balanced + unvisited | 0.285 | 0.151 | 0.523 | 1.285 | 1.595 | 0.384 | 2.227 | 2.083 |

M-only builds component-row image vectors; gather-only reads already materialized images. The combined unfused reference allocates and releases those intermediate images within its timed call. These are diagnostic stages with different allocation/cache behavior. Their individual medians must not be added to infer a production stage time, and the last row precludes a universal claim that this microbenchmark shows a fused speedup.

In the actual full proofs, fused M/gather is 0.66–0.80% of outer time for the four equal source distributions, and 0.38–1.61% across all large fixtures. It is not the current prover bottleneck. This supports fixing terminal weight generation before parallelizing that sequential loop. These mock maps contain three nonzeros per source, one nonunit coefficient and one affine constant; this result does not cover substantially denser EVM matrices.

## Why verifier time grows

The verifier never constructs an N-entry dense weight table. It contracts the public matrix and dyadic layouts [by rank-one term and public tile](https://github.com/morgana-gpt/zoltraak/blob/4d8d203b93f6bf576067d5ad525e38edb05df262/src/word_chiplets/functional.rs#L90-L141). Ring-switched Boolean port claims expand into up to 64 Frobenius rank-one terms per port, while an ordinary field port needs one. The current routine performs address equality products for each such term, tile and matrix entry.

There is also a duplicate contraction: [WordProgram::checked](https://github.com/morgana-gpt/zoltraak/blob/4d8d203b93f6bf576067d5ad525e38edb05df262/src/word_chiplets/protocol.rs#L480-L492) computes the entire contraction at the zero point merely to obtain its affine constant; [the word opening](https://github.com/morgana-gpt/zoltraak/blob/4d8d203b93f6bf576067d5ad525e38edb05df262/src/word_chiplets/word_opening.rs#L233-L255) then evaluates the full contraction again at the terminal point. A separate affine-constant pass and prepared/cached public contraction should avoid much of this repeated work. The measured tile dependence is valid evidence of the existing implementation, not a lower bound for this design.

The immediate implementation priorities from this run are native linear-time dense field weights, then reducing duplicate/cross-port public-functional evaluation on the verifier. The proposed earlier common-round ring/native schedule remains a separate integration task; these measurements use the existing later terminal-opening batching path.

## Reproduction and retained data

The driver and runner are [load_profile.rs](../../load_profile.rs) and [load_run.py](../../load_run.py). The runner freezes the exact Cargo-reported libraries and proc-macro shared libraries before compiling the standalone driver. It uses the existing `transforms-whir` artifact manifest, rather than choosing a library by filename pattern. Rebuild the runtime at the source commit above before reproducing on another machine; retained absolute paths are provenance, not portable dependencies.

The clean invocation, with environment `RAYON_NUM_THREADS=4`, was:

```text
load-profile <new-output-directory> 4096,65536 3 4 15 full
```

Recompute this summary and validate its accepted-proof counts, invariants and matching checksums with:

```text
python3 benchmarks/word-chiplets/load_summary.py <raw-output-directory> <summary-output-directory>
```

- [summary.json](summary.json): per-case metadata and median/min/max for every proof phase, family and diagnostic.
- [proof-runs.csv](proof-runs.csv): all warmup and measured complete proof observations, salts, checksums and byte sizes.
- [tiling-samples.csv](tiling-samples.csv): every diagnostic repetition and release time.
- [occupancy.csv](occupancy.csv): live and padded counts for all seventeen registry signatures in every fixture.
- [build-manifest.json](build-manifest.json), [clean-run-manifest.json](clean-run-manifest.json): exact build/linkage and execution provenance. The former's original timing phases are preflight and excluded.
- [evidence.json](evidence.json): hashes and sizes of the retained raw records and 22 actual round-one proof files. The raw directory and frozen executable/libraries remain outside Git under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/load-tiling-v2/`; no proof binaries or build products are published here.

The summary also records declared matrix nonzeros, live nonzero applications, affine constants, primary tiles and live/padded image bytes. No statistical confidence intervals, peak memory, CPU pinning, EVM gas or end-to-end transaction claims were measured in this pass.
