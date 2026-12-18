# Actual preword EVM catalogue visited once: producer-cost probe

This benchmark uses every actual definition of the maintained preword EVM catalogue with the old single-layer tiling and Rs64 backend. It does not substitute synthetic AND relations. The exact source is `journal-frontier-circuits.json`, 440,311,883 bytes, SHA256 `7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`. Its reviewed inventory has 855 Lean netlists plus 42 Rust definitions, totaling 897 components and 931,121 defined Boolean rows in the historical CSV. The driver derives current geometry from the frozen compiler, strictly checks every name and ID, and records every historical width, row/term count and tuple-shape difference against `compiled-costs.csv`. Frozen-compiler geometry is authoritative for the measured probe; the older CSV is a provenance comparison, not an assumed current dimension.

All 897 definitions have count one, including all 69 helpers marked unused in the physical source inventory. There is no message bridge, replacement relation, component remap, omitted conformation or dummy entry. The input program's real entry remains component 0. Public input, RAM endpoints and read-once input are empty.

Visiting mutually exclusive successful/fault conformations once does not make a valid EVM execution. This is an intentionally rejecting producer-cost probe: all production prover stages run, but ordinary local equations and global permutation balance may fail. Every emitted proof must reject. Its rejection latency is not a valid-proof verification benchmark, and no transaction-validity, throughput or gas claim follows from it.

The two patterns are zero ordinary frames and deterministic dense ordinary frames. In both, the actual Mul256 frame is valid zero multiplication, and the actual Keccak frame is `[F(0), 0]` in its 50-word `[output25, input25]` ABI. The regular packing path computes and commits its private midpoint. An actual word in a component with no Boolean or native local rows varies between samples, producing fresh commitments without changing the local ABC population. Its exact component ID/name/word is recorded; all its real ports are preserved.

Geometry-only mode exits after compilation and complete historical-drift extraction, before key construction or proving. The first smoke attempt stopped at a strict historical-width assertion before any key/proof: component 539 compiled to 24 words instead of the old CSV's 28. That exposed real compiler-version drift. The revised driver reports all such differences explicitly. Only the smoke mode is initially authorized after geometry review. It runs one unsubscribed zero-ordinary producer call and one separately traced same-witness call. Their entire proof bytes must match and both must reject. The later bounded pilot mode runs one warmup plus four unsubscribed samples for each pattern, and one separate same-salt traced diagnostic per pattern. No parameter sweep is part of this benchmark.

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

The large generated source export and its small inventory are external pinned inputs; this initial source checkpoint does not claim a from-Git reconstruction of that historical export or contain measured results. The current word DSL's 415-body inventory is a separate population and is not used here.

The geometry-only extraction completed before any key/proof. It confirms all 897 IDs/names, 931,121 defined and support-span Boolean rows, 864,863 syntactic nonlinear rows and 66,258 other rows, with 5,395,892 Boolean affine terms. Current source width is 41,072 words (2,628,608 bits), including 41,006 ordinary words (2,624,384 bits). Native R1CS rows are zero; the dedicated Keccak/Mul256 relations remain distinct. Ragged A/B/C allocation for one visit is 2,774,584 u64 channel packs, or 22,196,672 bytes.

The historical comparison has 75 field differences across 31 components: 471 fewer witness words and 22 canceled send/receive pairs. Boolean rows, Boolean terms, native rows and maximum tuple widths do not change. The full per-component metadata and exact field-level drift are retained in `benchmarks/word-chiplets/results/2026-12-18-original-evm-once/geometry.json`; provenance records the source/runtime/input hashes and geometry-only boundary. These are compiler-derived dimensions, not a timing result. Total sparse matrix support including ports and fixed Keccak entries is still pending the key-lowering smoke.
