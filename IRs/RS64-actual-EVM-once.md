# Actual preword EVM catalogue visited once: producer-cost probe

For all **897 actual preword EVM definitions visited once**, warmed complete producer medians were **1,297.819 ms** with zero ordinary frames and **1,752.021 ms** with deterministic dense ordinary frames, using four native workers and four Rayon workers. The separately traced IOP-root sums were 907.398 ms and 1,338.554 ms; inclusive traced producer time excluding commitment and PCS was 1,278.623 ms and 1,728.714 ms.

**These are intentionally invalid witnesses, not valid EVM executions or accepted proofs.** All actual relations and ports run; ordinary local equations and global balance are allowed to fail. Keccak and Mul256 frames are valid. Both traced diagnostics reproduce the complete untraced same-salt proof bytes exactly, and every emitted proof rejects as required. The phase budgets below are separate traced repetitions, not phase medians or differences taken from the untraced medians.

| Ordinary-frame pattern | Kept Boolean row-packs | Complete producer median | Four-sample range |
|---|---:|---:|---:|
| Zero | 459,291 | 1,297.819 ms | 1,281.942–1,312.657 ms |
| Deterministic dense | 790,973 | 1,752.021 ms | 1,744.890–1,772.220 ms |

Each pattern had one excluded warmup followed by four unsubscribed measurements. The first zero-pattern warmup cost 1,937.123 ms and includes first-use map/cache work. Dense-pattern warmup was 1,746.164 ms after those shared caches were populated. Witness construction, the independent ABC scan and key/setup are outside these primary producer timings; frame packing is included and separately recorded (medians 1.765 ms and 1.885 ms).

The same-trace nonoverlapping budgets are:

| Phase | Zero ordinary | Dense ordinary |
|---|---:|---:|
| Mul256 reduction | 1.142 ms | 1.049 ms |
| Keccak prefix | 10.747 ms | 10.751 ms |
| Common quadratic layer | 754.555 ms | 1,188.560 ms |
| Universal contraction | 133.746 ms | 131.073 ms |
| Initial tiling | 7.209 ms | 7.121 ms |
| **Five IOP roots above** | **907.398 ms** | **1,338.554 ms** |
| Scatter and linear-map preparation | 221.530 ms | 216.702 ms |
| OOD | 0.021 ms | 0.020 ms |
| Commitment | 1.886 ms | 1.868 ms |
| PCS opening | 32.128 ms | 11.051 ms |
| Unspanned producer residual | 149.673 ms | 173.437 ms |
| **Whole traced producer** | **1,312.637 ms** | **1,741.633 ms** |

The residual is measured but is not attributed to a particular operation. Within the common layer, nested Rs64 message costs were 479.366/815.381 ms, fold 8.682/13.935 ms, Boolean messages 20.551/27.091 ms, Boolean binds 12.396/19.472 ms and final Rs64 normalization 112.692/111.539 ms. These are nested diagnostic spans, so they must not be added to the root budget again. All paths/fields and native/bus spans are preserved in `diagnostics.json`.

The common measured dimensions are B = 2,628,608 source witness bits, G = 931,121 defined/support-span Boolean rows, and M = 10,214,328 nonzero construction entries before canonical combination, including the dedicated Keccak support. Of M, 5,395,892 are Boolean affine entries. There are 864,863 syntactic nonlinear rows and 66,258 other Boolean rows; native R1CS rows are zero, while the dedicated Keccak and Mul256 protocols remain present. Ragged A/B/C allocation is 2,774,584 u64 channel packs (22,196,672 bytes). Each actual row has one live instance and a 64-lane Rs64 instance cube, but zero-ABC row-packs are elided: zero ordinary frames still retain 459,291 row-packs because real affine constants exist. Dense frames retain 790,973. Thus this is a concrete empirical T(B, G, M, shape, values) point, not a universal cost formula from B and G alone.

The actual axes are component 10 bits, row 13 bits, source-input 14 bits and instance 6 bits. Source frames contain 41,072 words; regular packing adds the 25-word Keccak midpoint, yielding 41,097 compact words. WHIR's table is 65,536 words, with 41,984 words physically written in 41 lanes of 1,024 words; encoded-domain log is 17. Tuple width is 52 words. These dimensions are identical across both patterns.

Setup was measured separately: source compilation 5,004.570 ms, sparse lowering 429.677 ms, key construction 18,222.769 ms, source serialization 109.521 ms and key serialization 316.249 ms. Exact serialized source/key descriptions occupy 136,634,305 / 106,970,212 bytes. Whole-run peak RSS was 2,936,544 KiB (about 2.80 GiB) under the 24 GiB cap. Setup is not charged once per component or included in the producer medians.

Compact tables, exact diagnostic spans and input/runtime/proof/frame hashes are in `benchmarks/word-chiplets/results/2026-12-18-original-evm-once/pilot/`. The summarizer reproduces them from the raw run. Raw proofs/frames remain outside Git at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/original-evm-once-pilot-v1`. There is no gas, transaction-throughput or valid-proof-verification claim. No parameter sweep or further native run was performed.

The published [measured driver and timing boundaries](https://github.com/morgana-gpt/zoltraak/blob/1ece955f01e66f7621d21bdfabcdf07c78a1b477/benchmarks/word-chiplets/original_evm_cold_once.rs#L155-L187) retain the production producer and verifier. The [runner](https://github.com/morgana-gpt/zoltraak/blob/1ece955f01e66f7621d21bdfabcdf07c78a1b477/benchmarks/word-chiplets/original_evm_cold_once_run.py#L61-L125) pins external inputs/libraries and terminates/reaps children on interruption.

This benchmark uses every actual definition of the maintained preword EVM catalogue with the old single-layer tiling and Rs64 backend. It does not substitute synthetic AND relations. The exact source is `journal-frontier-circuits.json`, 440,311,883 bytes, SHA256 `7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`. Its reviewed inventory has 855 Lean netlists plus 42 Rust definitions, totaling 897 components and 931,121 defined Boolean rows in the historical CSV. The driver derives current geometry from the frozen compiler, strictly checks every name and ID, and records every historical width, row/term count and tuple-shape difference against `compiled-costs.csv`. Frozen-compiler geometry is authoritative for the measured probe; the older CSV is a provenance comparison, not an assumed current dimension.

All 897 definitions have count one, including all 69 helpers marked unused in the physical source inventory. There is no message bridge, replacement relation, component remap, omitted conformation or dummy entry. The input program's real entry remains component 0. Public input, RAM endpoints and read-once input are empty.

Visiting mutually exclusive successful/fault conformations once does not make a valid EVM execution. This is an intentionally rejecting producer-cost probe: all production prover stages run, but ordinary local equations and global permutation balance may fail. Every emitted proof must reject. Its rejection latency is not a valid-proof verification benchmark, and no transaction-validity, throughput or gas claim follows from it.

The two patterns are zero ordinary frames and deterministic dense ordinary frames. In both, the actual Mul256 frame is valid zero multiplication, and the actual Keccak frame is `[F(0), 0]` in its 50-word `[output25, input25]` ABI. The regular packing path computes and commits its private midpoint. An actual word in a component with no Boolean or native local rows varies between samples, producing fresh commitments without changing the local ABC population. Its exact component ID/name/word is recorded; all its real ports are preserved.

Geometry-only mode exits after compilation and complete historical-drift extraction, before key construction or proving. The first smoke attempt stopped at a strict historical-width assertion before any key/proof: component 539 compiled to 24 words instead of the old CSV's 28. That exposed real compiler-version drift. The revised driver reports all such differences explicitly. The narrow smoke runs one unsubscribed zero-ordinary producer call and one separately traced same-witness call. Their entire proof bytes must match and both must reject. The completed bounded pilot mode runs one warmup plus four unsubscribed samples for each pattern, and one separate same-salt traced diagnostic per pattern. No parameter sweep is part of this benchmark.

Timing boundaries are explicit:

- Parsing/compilation, sparse lowering, key construction and source/key serialization are setup costs.
- Witness construction and the independent actual-ABC scan are outside proving.
- Frame packing and complete producer wall time are recorded separately; primary times have no tracing subscriber.
- Diagnostic IOP-root sum comprises Mul256 reduction, Keccak prefix, common quadratic layer, universal contraction and initial tiling. These root spans do not overlap.
- Scatter/preparation, commitment and PCS opening root spans are separate. All root paths are taken from the actual trace (including its OOD root); unspanned residual is traced whole producer minus their sum, with no nested spans included. The IOP-root sum is not called the complete IOP time.
- Traced whole producer minus commitment and PCS is also reported as an inclusive diagnostic, including scatter, out-of-domain work and memory overhead. It is never mixed with unsubscribed medians.

The metadata distinguishes defined Boolean rows, syntactic nonlinear/other rows, actual A/B/C support spans, allocated row-packs, and per-pattern evaluated nonzero/violated ABC rows. Source witness bits, native rows, tuple widths, explicit sparse matrix entries plus the dedicated Keccak support inserted by the compiler, component/row/input axes and actual commitment geometry are recorded separately. This supplies a concrete point for an empirical T(B, G, M, shape) model, not a universal function of witness bits and gate count alone.

The runner compiles only the driver against hash-checked frozen source `74f7da4fa67f2c29d69c0b5fbdc71f8851c16675`, with four native workers and four Rayon workers under a 24 GiB address-space cap. No backend rebuild occurs. SIGTERM/KeyboardInterrupt terminate and reap the child. Generated frames/proofs/data remain outside Git.

```sh
python3 benchmarks/word-chiplets/original_evm_cold_once_run.py \
  --runtime-manifest /path/to/local-quadratic-native-v1/runtime-manifest.json \
  --source /path/to/journal-frontier-circuits.json \
  --inventory /path/to/journal-frontier/compiled-costs.csv \
  --mode smoke --output /fresh/artifact/path
```

The large generated source export and its small inventory are external pinned inputs; the benchmark does not claim a from-Git reconstruction of that historical export. Its measured results and exact input hashes are retained separately above. The current word DSL's 415-body inventory is a separate population and is not used here.

The geometry-only extraction completed before any key/proof. It confirms all 897 IDs/names, 931,121 defined and support-span Boolean rows, 864,863 syntactic nonlinear rows and 66,258 other rows, with 5,395,892 Boolean affine terms. Current source width is 41,072 words (2,628,608 bits), including 41,006 ordinary words (2,624,384 bits). Native R1CS rows are zero; the dedicated Keccak/Mul256 relations remain distinct. Ragged A/B/C allocation for one visit is 2,774,584 u64 channel packs, or 22,196,672 bytes.

The historical comparison has 75 field differences across 31 components: 471 fewer witness words and 22 canceled send/receive pairs. Boolean rows, Boolean terms, native rows and maximum tuple widths do not change. The full per-component metadata and exact field-level drift are retained in `benchmarks/word-chiplets/results/2026-12-18-original-evm-once/geometry.json`; provenance records the source/runtime/input hashes and geometry-only boundary. These are compiler-derived dimensions, not a timing result. Subsequent key lowering confirmed 10,211,127 explicit sparse entries plus 3,201 implicit Keccak entries, totaling 10,214,328 before canonical combination.
