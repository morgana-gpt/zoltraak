# Audit of the RS64 versus RMFE16 measurements

The isolated benchmark includes RS64's initial product message, interpolation, field fold, all subsequent cubic rounds and all six normalization rounds. I found no RS64-only omitted reduction stage. However, its approximately 5× advantage at 600M row-visits is an isolated-kernel result. Complete proofs on the same synthetic constraints show about 2×, and the reference mixer shows 1.2–1.6× under the configurations measured here.

This audit adds complete production proofs and an allocator control. It changes benchmark drivers and their optional dependencies; it changes no production prover or verifier algorithm. The source is commit `d77e2328db041268fe0f88897ac06451c04a201d`, based on the published RS64 cherry-pick result. The later shared-prover optimizations and optional GFNI implementation remain excluded.

## What the isolated comparison includes

The [RS64 kernel adapter](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/src/verifier/prover/axis_bench.rs#L520-L574) calls the production message and fold helpers. Its [normalization](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/src/verifier/prover/axis_bench.rs#L710-L743) scans the original operand bits and reduces all six low instance coordinates. At the largest size there are 24 main cubic rounds plus six normalization rounds; RMFE16 has 26 plus four. The benchmark checks every sumcheck boundary, the terminal product and normalization consistency. Fixed challenges replace the production transcript in this isolated experiment.

Both isolated modes exclude Fiat–Shamir/grinding, native constraints and the tuple bus, Keccak, matrix/witness consistency, commitment, tiling and PCS opening. Witness generation and adaptation to the benchmark's owned input container are also outside its timers. The component axis is a singleton. Its separately reported affine-map front end uses direct Boolean XORs, rather than production matrix evaluation. The isolated RMFE16 projection tiles jobs differently from the [production projection](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/src/verifier/prover/layer.rs#L164-L247), so isolated-kernel time is not production common-layer time.

The complete-proof control calls the [ordinary production proving pipeline](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/src/verifier/prover/mod.rs#L64-L116), including commitment, matrix/witness consistency and PCS opening. The production [RS64 message/fold](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/src/verifier/prover/layer.rs#L248-L302) and [normalization rounds](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/src/verifier/prover/layer.rs#L673-L707) run through that pipeline. Each complete proof is actually verified. Witness generation, frame packing, key preparation and verification are measured separately from proving.

## Complete proofs

All times below are medians of three measured proofs, in milliseconds, after warm-up. Runs are serialized, with 24 backend workers, 48 Rayon threads, native release flags and log inverse rate 1. The hardware is an AMD EPYC 7443P. The allocator is varied explicitly; profiles are compared within the same allocator arm.

| Workload | Allocator | Ordinary | RMFE16 | RS64 | RMFE16 / RS64 |
| --- | --- | ---: | ---: | ---: | ---: |
| Cyclic AND, 150M row-visits | System | 436.3 | 222.7 | 174.5 | 1.28× |
| Cyclic AND, 150M row-visits | Configured Jemalloc | 389.3 | 157.5 | 92.7 | 1.70× |
| Cyclic AND, 600M row-visits | System | 2272.1 | 1064.9 | 538.0 | 1.98× |
| Cyclic AND, 600M row-visits | Configured Jemalloc | 1524.2 | 597.8 | 312.3 | 1.91× |
| Reference mixer with public cells | System | 456.5 | 157.9 | 128.8 | 1.23× |
| Reference mixer with public cells | Configured Jemalloc | 340.9 | 138.2 | 88.5 | 1.56× |
| Reference mixer without public cells | System | 436.2 | 160.5 | 113.5 | 1.41× |
| Reference mixer without public cells | Configured Jemalloc | 319.8 | 127.0 | 77.6 | 1.64× |

The cyclic-AND cases use the previous 8,192-row constraints and deterministic witness generator, with 18,318 and 73,274 visits. Their exact logical areas are 150,061,056 and 600,260,608. The matrices select individual Boolean wires; “dense” describes the evaluated ABC table, not a dense coefficient matrix. There are no per-instance ports, public cells, RAM or Keccak in this case. The complete proof also contains an entry component, so its component axis differs from the isolated singleton.

The mixer uses the [existing reference relation and witness generator](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/examples/support/boolean.rs#L28-L99): 65,536 instances, 32 rounds, 2,048 AND constraints per instance and one public read-once cell per instance. Its bare control removes the public-cell port. Every mixer repetition has a different deterministic input. The [audit driver](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/benchmarks/rs64-audit/mixer.rs#L51-L126) retains the proof and verifies it. These results use 24 workers; the reference documentation's example command uses one worker, so these numbers do not reproduce an unspecified earlier benchmark configuration.

The matrix, commitment and opening costs are substantial. For 600M cyclic-AND row-visits, disjoint top-level production spans give:

| Stage, ms | System RMFE16 | System RS64 | Jemalloc RMFE16 | Jemalloc RS64 |
| --- | ---: | ---: | ---: | ---: |
| Scatter and linear maps | 15.5 | 15.5 | 46.6 | 17.7 |
| Initial commitment | 69.8 | 72.9 | 43.1 | 45.2 |
| Common quadratic layer | 530.3 | 107.4 | 395.9 | 118.9 |
| Universal matrix contraction | 5.9 | 5.8 | 5.3 | 5.6 |
| Initial tiling | 107.2 | 96.6 | 27.7 | 28.8 |
| PCS opening | 261.5 | 233.4 | 75.3 | 81.3 |
| OOD sampling | 2.1 | 2.1 | 2.6 | 2.8 |
| Other time outside top-level spans | 74.0 | 4.0 | 13.9 | 13.5 |
| Complete proving | 1064.9 | 538.0 | 597.8 | 312.3 |

The residual includes setup, input-buffer handling, unspanned release and transcript/finalization work; it is not attributed to a specific allocator operation. Nested spans are not added to their parents. Medians are computed independently, so table columns need not sum exactly. The complete common-layer timer also includes transcript operations, the native/bus reductions and component scheduling. Keccak and Mul256 paths have no workload in these fixtures.

## Allocator control

The [reference example](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/examples/boolean.rs#L1-L4) selects Jemalloc with feature `bench`; the previous isolated executable used Rust's system allocator. This audit's optional `audit-jemalloc` feature selects the same pinned dependency. On Linux it requests `dirty_decay_ms:-1,thp:always,metadata_thp:auto`, so the control changes page retention and huge-page advice as well as the allocator implementation. See the [pinned allocator configuration](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/allocator/src/lib.rs#L19-L37). This is a measured implementation/configuration effect, not evidence of an additional protocol improvement.

Repeating the isolated 600M reduction with the same source, three rotated samples per mode and warm-up gives:

| Isolated measurement, ms | System RMFE16 | System RS64 | Jemalloc RMFE16 | Jemalloc RS64 |
| --- | ---: | ---: | ---: | ---: |
| All reduction work from ABC | 570.5 | 120.3 | 362.6 | 103.6 |
| Of which regrouping / release | 184.9 | 2.4 | 5.1 | 4.7 |
| Including isolated scatter/maps | 642.8 | 188.8 | 503.9 | 244.0 |

The isolated advantage changes from 4.74× to 3.50× with this allocator control. The older sample was 5.0×, with 205 ms in RMFE16 regroup/release. The large regroup/release difference is therefore configuration-sensitive. Scatter in the standalone owned-container adapter also changes substantially; these front-end times should not be substituted for production scatter.

RS64 still has a smaller field table and less subsequent arithmetic: it groups 64 visits where RMFE16 groups 16. For this rectangular fixture, the initial ABC triple payloads are about 450 MB and 1,801 MB respectively. That 4× payload reduction is an implementation-level reason for a large kernel advantage, not a 4× prediction for complete proofs.

## Evidence and reproduction

There are 72 measured complete proofs, plus 52 successful warm-up/preflight proofs. All verify. Twelve altered-product proofs reject; eight changed-public-statement checks reject. The repeated kernel control has 24 measured reductions, eight warm-ups and eight incorrect-product rejections. The full-proof checks supplement the earlier ragged-size, malformed-gate and recursive checks; they do not add a formal soundness theorem.

For every matched case the source/witness is the same across Boolean profiles. All 36 matched pairs of measured proofs are byte-identical between the two allocator builds within each profile. The public mixer statements also match across all profiles. Proofs are expected to differ between Boolean profiles. [validation.json](validation.json) records these comparisons and proof hashes.

[samples.csv](samples.csv) contains every measured complete-proof stage. [result.json](result.json) contains medians/ranges, detailed span medians and the repeated kernel control. [manifest.json](manifest.json) contains source, executable and actual linked-library hashes, compiler artifact records, serial commands and raw-report hashes. Raw reports, proof streams, headers/statements and frozen binaries remain on the retained benchmark disk; build artifacts are not committed.

Build all three explicit binaries with `--release --locked`, `RUSTFLAGS='-C target-cpu=native'` and Cargo JSON output in `.local/system-final-build.jsonl`; build them again with `--features audit-jemalloc` into a separate target directory and `.local/jemalloc-final-build.jsonl`. The binary names are `dense-boolean-profile`, `axis-rmfe-profile` and `rs64-audit-mixer`, under `tools/evm-message-proof/Cargo.toml`. The [serial runner](https://github.com/morgana-gpt/zoltraak/blob/d77e2328db041268fe0f88897ac06451c04a201d/benchmarks/rs64-audit/run.py#L23-L106) freezes the exact reported artifacts, requires 32 GiB available memory and caps address space at 24 GiB. Run `python3 benchmarks/rs64-audit/run.py OUTPUT`, then `python3 benchmarks/rs64-audit/summarize.py OUTPUT`.

The complete-proof gain is real for these measured programs, but smaller than the isolated reduction ratio. This audit does not establish a speedup for a full EVM workload, nor reconstruct the exact environment of earlier RS64/RMFE16 benchmarks.
