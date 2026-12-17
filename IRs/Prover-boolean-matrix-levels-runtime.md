# Boolean matrix levels: same-binary proving results

Within-level parallel evaluation reduced the retained workload's inactive-matrix span from about 90–95 ms to 36–37 ms. Whole-proof medians improved at every measured size, from 203.577 to 133.075 ms at one copy and from 968.763 to 927.332 ms at 512 copies. Serial evaluation of the same cached plan isolates a smaller local gain, but its 512-copy whole-proof median regressed to 993.322 ms. These are original-workload results; adoption remains pending varied storage and selection/activation controls.

All **57 distinct proof-generation runs** have reported acceptance and changed-statement rejection. The independent saved-file audit confirms **19 selected↔serial and 19 selected↔parallel exact proof comparisons**, with identical headers/statements across modes. The selected runs are shared controls in those 38 comparisons and are counted only once. This audit ran no verifier, proof, key setup, build or arithmetic oracle; cryptographic acceptance comes from the retained harness executions.

## Control, inputs and accounting

This panel uses one executable, one native library and three explicit runtime modes from [core c4866c7](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/src/verifier/matrices.rs#L20-L60):

- `selected`: unchanged default selected-root traversal, with no level plan.
- `serial`: the complete Boolean group's cached levels/factor indices, evaluated serially.
- `parallel`: the same plan/arithmetic, dispatching independent nodes within a level.

Native/slot groups and the outer group loop stay serial. The [design, mathematical argument and implementation checks](Prover-boolean-matrix-levels.md) remain separate from these actual proving measurements. [Caller activation and plan preparation](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/benchmarks/prover-matrix-levels/evm_workload_scaling.rs#L234-L257) happen during setup, before proving timers.

The independently supplied literal claim, 985-component source and existing closed nested-success witness are unchanged. Typed public adapters produce the same 998-component key, program ID `404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f`. Parameters are protocol 14, Ordinary Boolean profile `(x_max,y_max,z_max,chunk_bits)=(24,24,16,8)`, inverse rate log 1, source tuple width 52 words, global input_bits/output_bits 14/13 and physical tuple width 56 words. Native CPU compilation uses `-C target-cpu=native`, 24 backend workers and `RAYON_NUM_THREADS=48`.

Each mode runs in a separate process: one one-copy warmup, followed by three measured rounds over 1/2/3/4/64/512 copies. Starting size rotates each round. This gives 19 runs per mode, 57 total, including three warmups; tables exclude warmups. Modes were not interleaved or order-counterbalanced. Three samples give descriptive ranges, not confidence bounds.

The workload is repetition of an already closed PermCS workload, with repeated run/state/allocator origins and distinct public read-once addresses. It is not a block, transaction batch, or one larger EVM message. Each copy has 445 source visits and 17 native Keccak permutations. For n copies, there are 480n+1 total visits, 35n public rows, 15,653n+1 packed words and one singleton backend anchor. The [repetition construction](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/benchmarks/prover-matrix-levels/evm_workload_scaling.rs#L36-L83) is unchanged.

## Whole proving time

Times are milliseconds, shown as median [minimum, maximum] across three measured samples. The rightmost column compares parallel mode with the same-binary selected control.

| Copies | Selected | Serial levels | Parallel levels | Parallel change |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 203.577 [198.165, 207.780] | 180.066 [176.354, 188.648] | 133.075 [129.428, 142.672] | −34.63% |
| 2 | 218.813 [216.404, 225.768] | 203.603 [196.451, 203.919] | 144.869 [143.165, 151.465] | −33.79% |
| 3 | 216.626 [212.764, 217.554] | 199.820 [195.855, 213.140] | 143.191 [142.338, 154.162] | −33.90% |
| 4 | 226.338 [219.160, 228.378] | 210.656 [203.798, 215.511] | 151.963 [149.351, 161.163] | −32.86% |
| 64 | 343.438 [334.576, 368.466] | 332.117 [327.621, 340.963] | 275.124 [268.022, 288.277] | −19.89% |
| 512 | 968.763 [939.699, 1048.509] | 993.322 [992.318, 1091.111] | 927.332 [914.103, 1006.644] | −4.28% |

Packing, the packed-witness clone, source compilation, key/plan setup and verification are outside `prove_ms`. [The timer and negative check](https://github.com/morgana-gpt/zoltraak/blob/c4866c7a3340a58bc097fb5550394b446358d642/benchmarks/prover-matrix-levels/evm_workload_scaling.rs#L353-L385) are retained verbatim. Verification medians at one copy were selected/serial/parallel 190.096/191.847/215.404 ms; at 512 copies they were 268.955/263.892/269.069 ms. The small parallel-mode verification increase has no established cause in this study; the verifier relation is unchanged. The full [ranges](data/boolean-matrix-levels-runtime/ranges.csv) include verification, packing, resources and every reported phase.

## Matrix spans and controls

The inactive-matrix span covers all remaining groups, selection and aggregation. Level-wall time is only the complete Boolean group's evaluator. Values below are per-size medians, not additional runs.

| Copies | Selected inactive | Serial inactive | Parallel inactive | Serial Boolean wall | Parallel Boolean wall |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 93.223 | 73.806 | 36.405 | 47.724 | 10.639 |
| 2 | 94.503 | 75.469 | 36.651 | 47.765 | 10.473 |
| 3 | 89.296 | 75.380 | 36.609 | 49.265 | 10.569 |
| 4 | 91.595 | 73.398 | 37.210 | 48.014 | 10.600 |
| 64 | 92.130 | 71.830 | 36.567 | 46.583 | 10.543 |
| 512 | 90.671 | 71.064 | 35.871 | 45.973 | 10.123 |

Across these size medians, serial node-evaluation totals are 43.287–46.525 ms versus parallel 5.321–5.578 ms. Serial scatter totals are 1.797–1.879 ms versus parallel 3.900–4.098 ms. Fresh factor preparation remains about 0.034 ms. Those totals sum the 29 sequential level spans; they must not be added to their enclosing evaluator wall span. Callbacks have no per-worker tracing spans. Other parent/child spans also nest, so summing all profile entries would double-count time.

Source-fold medians remain close: selected 8.546–8.770 ms, serial 8.736–8.900 ms and parallel 8.560–8.675 ms. At 512 copies the common quadratic-layer median is selected 583.390, serial 605.592 and parallel 578.247 ms. The serial whole-proof regression accompanies that larger common-stage value despite its smaller matrix span. This panel does not establish the cause; differences of separate stage medians do not form an additive explanation of total-time differences. [Every sample and phase](data/boolean-matrix-levels-runtime/runs.csv) is retained.

## Setup and memory

| Mode | Source compile ms | Key/setup ms | Included plan construction ms | Persistent plan capacity bytes |
| --- | ---: | ---: | ---: | ---: |
| Selected | 5,380.071 | 20,042.119 | None | 0 |
| Serial | 5,280.011 | 20,156.056 | 107.315 | 14,600,176 |
| Parallel | 5,309.124 | 20,343.923 | 108.774 | 14,600,176 |

“Source compile” is the retained circuit-source preparation phase, not Rust compilation. Plan construction is inside key/setup, not proving. The 14.6 MB capacity includes the plan object and vector capacities, excluding temporary construction buffers and the containing OnceLock. Both level modes report 2,665 roots, 646,960 nodes, 29 levels, maximum width 57,093, 715 native Sum factor descriptors and 354,154 occurrences. Per-point factors and values are fresh, not part of the persistent cache.

Maximum reported process RSS was selected/serial/parallel 4,030,156/3,951,328/3,941,340 KiB. These are lifetime high-water marks across setup and the full sequence, not per-proof allocation or an isolated plan-memory measurement. The raw per-proof RUSAGE deltas and setup spans remain in [reports](data/boolean-matrix-levels-runtime/selected-report.json) and [setup table](data/boolean-matrix-levels-runtime/setup.csv).

## Saved-result audit and provenance

The [independent audit](data/boolean-matrix-levels-runtime/audit.json) and [read-only audit source](data/boolean-matrix-levels-runtime/audit.py) check:

- 57 unique saved proof files, their lengths/hashes, all reported acceptance/negative flags, the exact rotating schedule and identical repeated bytes within each size/mode.
- Both 19-comparison proof sets, identical header/statement files for all six sizes, and the parent's [parity record](data/boolean-matrix-levels-runtime/root-parity.json).
- The one-copy public statement reconstructed independently in Python from the literal typed claim and source-frame counts, followed by exact count/public-row repetition, singleton anchor and saved validation counters.
- Count-derived instance widths, packed-width word bits, tile membership/alignment and PCS lane metadata. This is not fresh key-based reconstruction of every header constraint.
- All 12 unique frozen build/input records, the manifest hash and native runtime fingerprint. The 469,616,101-byte source file, witness and independent claim still match their frozen hashes.

Negative verification flips the first read-once packet tag from 89 to 88. It does not independently mutate a semantic storage root or output. This audit confirms retained decisions and file parity, rather than rerunning cryptographic verification.

| Frozen artifact | SHA256 |
| --- | --- |
| Same executable for all three modes | `23b0db79ed039701435d9ee1fc3fcd33d6a9a2564f1b8be389879391e177ea6e` |
| Native runtime library | `29c8abc620b90e0816e7ec9a1ca1d25dfe552d4690bcaa9ed73322f0508693b6` |
| Source circuit library | `bcd0ab46feaa333f62962ca3bf78575cbbf52fd0719681e00e64e848d995801f` |
| Witness | `a038b07f8e0391d5dd58e257a4aa33edf94aa7de2b912a5046772e142d4fff3a` |
| Independent typed claim | `e683a0bcc3cc95c9f1a7c56d4b26032cdfd2053e3ab2b8bf44c87656a9774fa8` |

The [root manifest](data/boolean-matrix-levels-runtime/root-manifest.json), [frozen file records](data/boolean-matrix-levels-runtime/frozen-files.json), [proof hashes](data/boolean-matrix-levels-runtime/proof-files.csv), [artifact hashes](data/boolean-matrix-levels-runtime/artifact-files.csv), [raw selected](data/boolean-matrix-levels-runtime/selected-report.json), [serial](data/boolean-matrix-levels-runtime/serial-report.json) and [parallel](data/boolean-matrix-levels-runtime/parallel-report.json) preserve the panel. The inherited `baseline_commit` report literal is historical; runtime provenance is core `c4866c7a3340a58bc097fb5550394b446358d642` and the manifest's actual executable/library hashes. Caller-source changes are explicit mode activation and reporting, not byte-identical old probe source.

As a separate historical reference, the [prior composition panel](https://github.com/morgana-gpt/zoltraak/blob/a8ccc6a9b01bebf5c449f57e1fb4d0d98ccabbe7/IRs/Prover-boolean-fixed-xor-runtime.md#L23-L68) measured one-/512-copy medians 199.136/991.998 ms, versus the new selected control's 203.577/968.763 ms. The [complete default-reference table](data/boolean-matrix-levels-runtime/default-reference.csv) keeps all six sizes. These are separate runs/builds, not another controlled arm: source path and local dependency fingerprints for `zoltraak_dsl_macros`, `zoltraak_witness_runtime` and `zoltraak_bitz` differ. These differences do not affect the stronger same-executable three-mode comparison, but prohibit treating the historical reference as strict bytecode isolation or attributing its small differences to the level evaluator.

Full binary/proof/source artifacts stay on HDD under `/home/codex/work/evm-message-proof-artifacts/boolean-matrix-levels-runtime/`; generated binaries and proofs are not committed. This result supports testing the opt-in on varied storage and activation patterns. It does not resolve the complete-group work amplification for sparse selections, thin/deep keys or an automatic default policy.
