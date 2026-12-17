# Fixed topology plans for source-matrix evaluation

Status: equivalent-runtime prototype, not adopted. Actual paired proofs pass exact byte parity, but timings expose a systematic unchanged-kernel regression. The program, matrix coefficients, field basis, equations, statement, transcript and protocol parameters are retained.

## Definition and equivalence

A **root list** is one ordered group of local matrix roots evaluated at a common row/source point. The native, Boolean and port groups have separate points. A **topology plan** consists only of that fixed root list and the ascending IDs of all graph nodes reachable from it. Root repetitions and output positions are retained. It contains no challenge-dependent field value.

For a validated graph, every child ID is smaller than its parent ID. Induction over the plan therefore gives the same node value as the existing dependency-discovering evaluator: constants, aliases, splits, edge coefficients, suffix factors and sums use the same arithmetic implementation and ordering. Thus evaluating all roots and selecting any ordered subset gives exactly the old selected-root values at every admissible point.

Each authoritative matrix key privately derives three immutable plans after validating its graph and directory. They are omitted from serialization and program identity. Point rank and root dimensions remain checked at evaluation time. Deserialized keys derive fresh plans from their own validated graph.

For a group with R roots and S selected root positions, the runtime rule is:

- S is empty: skip the group.
- |S| < ceil(|R| / 2): use the existing selected-root evaluator.
- Otherwise: evaluate the fixed all-roots plan, then accumulate only selected positions in their existing order.

The rule depends only on public matrix dimensions and selection, and the same plan works when selections change. Cache size is fixed per key. Every required inactive matrix value is preserved, including its off-cube value. The portable evaluator and sparse-entry contraction remain available as independent value oracles.

## Counted tradeoff

The frozen current source has 985 components; the typed public adapter produces a 998-component key. Its admitted-message fixture visits 120 physical components. These counts are topology work at separate group points, not a union of global graph IDs.

| Group | Selected inactive nodes | All-root nodes | Extra | Selected dependency edges | All-root edges | Extra |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Native | 0 | 0 | — | 0 | 0 | — |
| Boolean | 581,275 | 646,960 | 11.30% | 859,680 | 959,243 | 11.58% |
| Ports | 155,605 | 169,023 | 8.62% | 215,660 | 233,858 | 8.44% |
| Total across group points | 736,880 | 815,983 | 10.73% | 1,075,340 | 1,193,101 | 10.95% |

All-root evaluation avoids repeated dependency discovery but performs the additional arithmetic above. It can lose on other selections; the half-group fallback limits that risk without assuming a fixed workload. Factor values are recomputed at every point using the original per-evaluation suffix cache. Suffix-ID compilation is deferred.

Plan construction belongs to key setup and is traced separately as `Prepare all-root graph plans`, with named native/Boolean/port child spans. The three plan headers plus boxed root/order arrays occupy 6,821,552 bytes (6.51 MiB); allocator overhead and the enclosing `OnceLock` bookkeeping are excluded. Native/Boolean/port plan storage is respectively 48 / 5,197,048 / 1,624,456 bytes. Setup time is reported separately from proving time.

One native tool-profile setup observation on the current 998-component key:

| Group | Plan setup, ms | Plan headers and arrays, bytes |
| --- | ---: | ---: |
| Native | 0.000720 | 48 |
| Boolean | 16.705014 | 5,197,048 |
| Ports | 4.991713 | 1,624,456 |

The enclosing plan-setup span took 21.705617 ms. Full key setup took 20,309.436 ms, separately from source compilation. These are single setup observations with inclusive spans, not matched proof timings.

## Validation and reproduction

The native runtime uses the maintained tool manifest with `RUSTFLAGS='-C target-cpu=native'`, default/prover/BitZ features and `cargo build --release --locked --manifest-path tools/evm-message-proof/Cargo.toml`. Its tool lockfile SHA256 is `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`.

Focused root-workspace checks use their separately recorded lockfile; they do not replace the tool-profile runtime artifacts. Root-workspace lockfile SHA256 is `c2c59ca0b3b3fe23e31f3325705e8aa35ac25b35c6973c108d1531f5ad76580b`.

The paired runtime measurement uses the extended/rusage harness from published commit [e16ec9bde94c5254374f05747a09ed3016de7922](https://github.com/morgana-gpt/zoltraak/blob/e16ec9bde94c5254374f05747a09ed3016de7922/examples/evm_workload_scaling.rs#L1-L25), adapted identically in both arms to assert the current 985-source/998-component fixture and its exact key ID. The baseline runtime is published main `e2801140530aeaf979251c57a074806ac17d1478`; the candidate retains the same program/claim, profile and security parameters. The 445 source visits, 17 Keccak calls and 35 public rows per copy are unchanged.

The initial old-assertion 897/910 harness was rejected before any proof because the current Rust helper ABI no longer runs that old fixture. That is a fixture/harness mismatch, not a matrix-value failure. Its first handoff binary is marked superseded in the build provenance. Both adapted current-fixture arms are now frozen and report identical validated closed workloads at 1, 2, 3, 4, 64 and 512 copies. Shared source SHA256 is `6d64112b211a572e2884e8591161042d63737c078990dd5bf265cae6d5ce9ce3`; baseline executable SHA256 is `8a4aecbed89f6c69c117494fb56d9e05de218fa92718c08e59f82b0e38cb3c94`, candidate `95b49b5e1e2c5ff178bb994e317c95fab4642d306ca86ea0c5710e9f2bb17459`. Actual paired current-fixture proof results are below; no successful old-fixture benchmark is claimed.

Focused validation passed for constants, aliases, shared DAG nodes, suffix factors, repeated roots, invalid dimensions and graph appends; all/empty/single/sparse/dense/changing selections; ordinary/RMFE and native-word/bit views; and authored-graph serialization round trips. Four distinct deterministic off-cube points on the complete current key agreed exactly with both the portable-E evaluator and normalized sparse-entry contraction. The current key ID is unchanged. No-prover library and default-feature all-target checks passed.

The numerical oracles ran at core commit [fbe3ada: matrices/tests.rs:164–254](https://github.com/morgana-gpt/zoltraak/blob/fbe3ada8f63ad94379f109fd9cfa6ba8b039dac9/src/verifier/matrices/tests.rs#L164-L254). Its successor adds only [named setup child spans](https://github.com/morgana-gpt/zoltraak/blob/b314b8de98bda4b830c363be11c8f154f7547f3d/src/verifier/matrices.rs#L273-L294); the final tool build and all-target check include those spans. It preserves the same plan construction order and arithmetic.

Implementation: [private plan and storage accounting](https://github.com/morgana-gpt/zoltraak/blob/b314b8de98bda4b830c363be11c8f154f7547f3d/src/recursive_tensor.rs#L99-L115), [construction and shared evaluation](https://github.com/morgana-gpt/zoltraak/blob/b314b8de98bda4b830c363be11c8f154f7547f3d/src/recursive_tensor.rs#L494-L589), and [selection/fallback with original aggregation order](https://github.com/morgana-gpt/zoltraak/blob/b314b8de98bda4b830c363be11c8f154f7547f3d/src/verifier/matrices.rs#L378-L407).

Raw evidence is in `IRs/data/fixed-root-topology-{build,matched-build,validation,counts,comparison,full-key-oracle,key-setup}.json`. The count/setup/harness `.rs` files beside them are inert reproducer artifacts; their helper paths and exact link commands are recorded in the build manifests. No build executables or generated circuit exports are committed.

## Actual matched proof results: hold adoption

The parent ran both current-key arms serially, with one cold warm-up and three rotated rounds at each size. All 19 proofs in each arm verify and reject a changed statement; an independent file comparison confirms all 19 paired proof byte strings, all headers/statements and the validation record are identical. These are closed PermCS repetitions with repeated allocator/run origins, not a transaction batch.

| Copies | Baseline median (range), ms | Candidate median (range), ms | Median change, ms |
| --- | ---: | ---: | ---: |
| 1 | 207.224 (197.352–214.969) | 193.044 (191.023–201.099) | -14.180 |
| 2 | 218.748 (212.643–224.634) | 212.057 (207.810–225.228) | -6.692 |
| 3 | 219.326 (216.753–221.185) | 217.078 (211.259–220.614) | -2.247 |
| 4 | 215.705 (215.342–231.072) | 222.941 (219.297–228.434) | +7.237 |
| 64 | 390.247 (375.587–419.569) | 383.250 (378.818–405.669) | -6.997 |
| 512 | 1287.860 (1267.219–1343.043) | 1344.215 (1329.070–1452.741) | +56.355 |

Warm-ups remain in the raw reports and are excluded from these medians. The results are mixed; the candidate is not adopted. At 1× it improves the median by 14.180 ms, while 4× and 512× regress. Preserve every sample and range; these data do not establish a stable scaling law. Peak reported RSS is 4,006,156 KiB baseline and 4,043,864 KiB candidate.

Reachability discovery falls from about 21 ms to absent, as intended. However, the source-fold span rises systematically at every size: baseline medians 10.51–10.65 ms, candidate 16.16–16.37 ms. That span includes source-vector preparation, adjacent-product/fold kernels, allocations and transcript rounds. Its source is unchanged. Node evaluation also increases: the plan deliberately evaluates about 11% more graph nodes, but the observed evaluation cost can rise more. These regressions require investigation rather than attributing the whole result to measurement noise.

The build audit matches compiler, feature set, target, release profile, native flags and configuration. All 79 baseline-named external rlib archives are byte-identical in the candidate target; the three changed local-package fingerprints are explained by isolated source paths, with no local dependency source change. The raw harness report's historical `baseline_commit=1ac228...` marker is inherited metadata; authoritative compared runtime commits are e280114/b314b8d in the matched-build manifest.

Static disassembly identifies a concrete regression inside the unchanged `product_round` wrapper. Its native body keeps the same 66 carry-less-multiply instructions, but the candidate performs two out-of-line iterator `Chain::fold` reductions per 16-element chunk; the baseline inlines both. Its stack frame subtraction grows from 528 to 920 bytes, and instructions referencing `%rsp` grow from 52 to 115. `fold_adjacent` has identical relocation-normalized instruction shape. This maps to the pinned dependency's [eight-product iterator reduction](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/primitives/src/field/f128x8.rs#L249-L256), called by its [adjacent dot loop](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/pcs/src/whir.rs#L323-L353).

This is strong evidence of a code-generation/inlining problem in the regressed phase, not a measurement of its isolated cost. The wrapper and timed source-fold driver remain [unchanged source](https://github.com/morgana-gpt/zoltraak/blob/b314b8de98bda4b830c363be11c8f154f7547f3d/src/verifier/prover/open.rs#L70-L116). The next controlled experiment is a separate kernel-only candidate; topology should stay out of main until the tradeoff is understood. No additional proof run was performed by this child.

Raw records: `fixed-root-topology-{baseline,candidate}-proof-report.json`, `fixed-root-topology-proof-{summary,parity}.json`, `fixed-root-topology-{dependency,assembly}-audit.json` beside the earlier build/oracle/setup records.
