# RMFE across constraint rows or component visits

This experiment compares isolated Boolean R1CS reductions before implementing a per-component orientation choice. It does not change the production proof profile, verifier, key or EVM program. Build with the opt-in `axis-bench` feature and the `axis-rmfe-profile` binary. The benchmark uses the pinned backend's polynomial RMFE, credited there to Hashcaster 2. The benchmark driver is [main.rs](main.rs), the arithmetic adapter is [axis_bench.rs](../../src/verifier/prover/axis_bench.rs), and [run.py](run.py) / [summarize.py](summarize.py) reproduce the measurements and tables.

## Definitions

A **constraint row** r is the equation aᵣ(w) bᵣ(w) + cᵣ(w) = 0. Each of aᵣ, bᵣ, cᵣ is a Boolean affine map of one component witness w. A **component visit** t supplies one such witness. R is the number of constraint rows; N is the number of component visits. The evaluated ABC table consists of these three bits for each pair (r,t).

Here **x packing** means packing sixteen constraint rows, and **y packing** means packing sixteen component visits. The existing backend calls the constraint-row coordinate `a` and reserves `x` for a source-witness coordinate; x in this experiment is the proposed packing direction, not that API field.

The embedding E sends sixteen bits to a binary polynomial of degree at most 23. The linear projection P sends a product polynomial of degree at most 46 back to sixteen bits, satisfying P(E(u) E(v)) = u AND v. For a group of sixteen ABC triples, form E(a) E(b) + E(1¹⁶) E(c). Its projection is the sixteen original residuals. Incomplete groups contain zero ABC triples in their absent positions; E(1¹⁶) remains the same constant.

## Compared reductions

- `ordinary-current`: the unchanged production Ordinary constructor and cubic sumcheck, binding component-visit coordinates before constraint-row coordinates. Its packed Boolean first message and delayed materialization are selected by the production heuristic.
- `ordinary`: the same Boolean cubic arithmetic in a constraint-row-first schedule. This extra control separates scheduling effects from RMFE effects. Its delayed-materialization decision mirrors the production size heuristic for the transposed table.
- `x`: evaluate Boolean affine maps, transpose ABC, embed groups of sixteen constraint rows, project products, then use field cubic sumcheck.
- `y`: evaluate Boolean affine maps, embed groups of sixteen component visits, project products, then use field cubic sumcheck. A second y variant, `y-w`, first embeds w and then applies the affine maps. Its complete measured stage total includes witness encoding, encoded maps, layout and normalization, plus the original bit ABC cache used by this prototype. Its encoded maps are checked against the bit-map result.

All modes start with the same frames and affine maps. Affine-map application here is a direct XOR implementation on packed bit planes or encoded u32 polynomials. It does not use the production v-spark graph evaluator or its reusable matrix decomposition. Accordingly, front-end measurements are specific to these kernels, not production scatter-and-map measurements.

For each packed mode, equality weights on the four packed coordinates project the 47-coefficient product polynomial to the original zero residual claim. Evaluation at a field challenge gives the cubic sumcheck's incoming claim. Each message is checked against its incoming claim; the final claim is checked against the terminal ABC triple and equality weight. A random combination of the three terminal ABC values is normalized through four additional degree-two sumcheck rounds back to an original ABC evaluation. This normalization, including the scan of original bit planes, is timed.

## Shared component-visit tail

In the experimental schedule, constraint-row rounds come first. Both packed modes then bind high component-visit coordinates with the same challenge fixture. During the final four low component-visit rounds, x performs cubic rounds while y performs its degree-two normalization. Finally, x normalizes its four packed constraint-row coordinates. The Ordinary row-first control also separates high and low component-visit coordinates in this way.

This schedule exposes arithmetic that can share challenges. It does not implement message batching, component-selection commitments, Fiat–Shamir ordering or a combined hybrid verifier. In a real hybrid protocol, the low constraint-row challenges for x would be sampled later than the corresponding challenges for y; they need not be equal. The fixed benchmark fixture chooses equal coordinates to let an independent original-table oracle compare all four terminal answers. Final linear claims still differ in their constraint-row weights; integrating their reconciliation remains protocol work.

Constraint-row and component-visit cubes are zero padded to powers of two, each with at least four coordinates. The minimum sixteen-position envelope makes packing and the shared low-coordinate schedule uniform, even for N < 16. This is not a claim that the production Ordinary shape always uses this minimum.

## Measurements and checks

`from_abc_ms` includes orientation-specific layout/encoding, product projection, field-table construction or Boolean materialization, all messages and binds, axis regrouping, and packed-coordinate normalization. It excludes witness generation, input scatter, Boolean affine-map evaluation, independent oracle checks, and independent front-end variant measurements. `from_w_ms` adds measured input scatter and Boolean affine-map evaluation. For `y-w`, only `from_w_ms` is meaningful because it starts by encoding w; `kernel_ms` is its reduction after encoded maps. These are isolated-kernel timings; commitments, bus/Keccak reduction, matrix/witness consistency, PCS openings and verifier time are outside this experiment.

`y-w` has no `from_abc_ms` because its front end starts at w. Its `from_w_ms` is the sum of directly timed scatter, bit-map cache construction, witness encoding/encoded-map application/layout, and nonlinear reduction/normalization. Allocation and release inside the encoded-map function are included in an enclosing front-end timer. The original bit ABC cache is needed by this normalization implementation and is charged. A future implementation could bind the resulting linear functional directly to w and avoid that cache; this experiment does not assume that improvement.

The actual EVM families are copy-fragment, single scratch declaration, memory growth, PUSH, and trie child-reference decoding, using complete original local frames from the retained nested-success fixture. Repetitions cycle those complete frames and do not assert that they form a new EVM execution. The cyclic-AND control has the same 8,192 rows and deterministic input generator as the earlier dense benchmark.

Every run checks product projection, cubic boundaries, normalization boundaries and terminal equations. Small cases also check every original local equation and compare with an independent direct Boolean multilinear evaluation. Across all modes/counts/repetitions, the final original ABC value must agree. Incorrect product witnesses must violate a reduction boundary, with the local-equation precheck disabled. These are executable arithmetic checks, not a formal soundness theorem or full verifier acceptance.

Native release flags apply to the whole dependency graph; backend workers = 24 and Rayon threads = 48. Timed work is serialized. Fresh compiler-artifact records identify the binary and library used; generated frames/binaries are kept outside Git. Sample medians and ranges are descriptive. For `ordinary-current`, the raw axis-two timer is exported as `current_constraint_rows_ms`: that compatibility control binds constraint rows where the new schedule binds high component-visit coordinates. The other modes export `shared_high_y_ms`.


## Results

The retained final cohort contains 2,355 timed reductions and 345 untimed warm-ups. Every reduction satisfies its projection/sumcheck/terminal checks, and all five variants agree on the original ABC evaluation. 2,100 timed small-case reductions also pass the independent direct Boolean opening oracle. All ten deliberately incorrect-product controls reject at reduction boundaries. These checks are for the isolated arithmetic; there are no new full proofs or new verifier-acceptance results.

The low-visit cohort has seven rotated samples per family/count/mode, with counts 1, 2, 4, 8, 15, 16, 17, 32, 64, 256 and 1,024. It covers five actual EVM families plus the 8,192-row cyclic-AND control. The large dense cohort has three rotated samples at the earlier 150M/300M/600M logical areas. Only the final `measured-direct-y` cohort is pooled here; earlier development/preflight runs remain separate. Every sample, including ranges, is retained in [samples.csv](samples.csv); [result.json](result.json) includes all medians/ranges and phase medians, and [manifest.json](manifest.json) records source/binary/input hashes and commands.

From evaluated ABC, medians in milliseconds, including encoding/layout, all sumcheck work and packed-coordinate normalization:

| Workload | Visits | Current Boolean | Row-first Boolean | x RMFE | y RMFE |
| --- | ---: | ---: | ---: | ---: | ---: |
| Memory growth, 1,967 rows | 1 | 0.945 | 0.206 | 0.098 | 0.442 |
| Memory growth, 1,967 rows | 16 | 1.294 | 1.113 | 0.280 | 0.488 |
| Memory growth, 1,967 rows | 1,024 | 6.832 | 6.427 | 3.509 | 2.572 |
| Scratch declaration, 257 rows | 1 | 0.247 | 0.040 | 0.051 | 0.116 |
| Scratch declaration, 257 rows | 16 | 0.271 | 0.216 | 0.126 | 0.114 |
| Scratch declaration, 257 rows | 1,024 | 2.173 | 2.952 | 2.063 | 0.583 |
| Cyclic AND, 150M row-visits | 18,318 | 443.7 | 461.4 | 209.9 | 178.9 |
| Cyclic AND, 300M row-visits | 36,637 | 852.5 | 888.7 | 350.2 | 333.7 |
| Cyclic AND, 600M row-visits | 73,274 | 1664.8 | 1876.5 | 844.0 | 661.6 |

The crossover depends on both R and N. x saves nearly all unused packing positions when N is small. y overtakes x earlier on the small scratch component and later on memory growth; the larger copy-fragment component is still close at 1,024 visits. Row-first Boolean is best for the single-visit scratch component, so a measured policy may reasonably retain an unpacked option. The production-order control matters: scheduling alone accounts for part of the gains on small cases, while at large area its original visit-first order remains the better Boolean schedule.

From complete local w, including scatter and maps as well as the reduction, medians in milliseconds:

| Workload | Visits | Current Boolean | x, ABC then encode | y, ABC then encode | y, encode w then maps |
| --- | ---: | ---: | ---: | ---: | ---: |
| Memory growth | 1 | 1.141 | 0.294 | 0.636 | 0.851 |
| Memory growth | 1,024 | 7.135 | 3.820 | 2.916 | 3.222 |
| Scratch declaration | 1,024 | 2.329 | 2.208 | 0.747 | 0.867 |
| Cyclic AND, 600M row-visits | 73,274 | 1775.3 | 952.0 | 771.5 | 786.2 |

Encoding w first is not automatically faster in this implementation. It avoids a separate ABC encoding but creates encoded witness columns and retains a bit ABC cache for normalization. At 600M row-visits its encoded front end costs 63.6 ms in total, including 11.2 ms encoding, 24.7 ms encoded affine maps and 26.8 ms layout. The 9.1 ms original bit-map cache is additional and charged. Scatter is about 103 ms. For tiny cases, release of many separately allocated encoded columns is material; the enclosing front-end timer includes that release. These are costs of this prototype's storage/normalization, not lower bounds for the proposed protocol.

At 600M row-visits the breakdown from evaluated ABC is:

| Phase, milliseconds | x RMFE | y RMFE |
| --- | ---: | ---: |
| ABC layout and encoding | 54.1 | 58.3 |
| Product-polynomial projection | 117.1 | 108.1 |
| Field tables and encoded-buffer release | 134.8 | 69.3 |
| Cubic messages | 112.7 | 114.1 |
| Cubic binds | 90.7 | 80.9 |
| Axis regrouping and buffer release | 253.7 | 220.3 |
| Original-table projection and low-coordinate normalization | 80.3 | 13.3 |

Phase medians are independent and need not sum exactly to the median parent. In this implementation x's original-table projection is noticeably more expensive, and its field-table/axis layout also costs more. The shared high-visit rounds are only a small part of these single-component measurements; most work is before that tail. A mixed-component benchmark is still needed to price actual challenge/message reconciliation and component-axis costs.

## Consequence for the proposed protocol

The data supports keeping both packing directions available. It does not support a universal threshold at N = 16 or an EVM-wide speedup estimate. A policy should consider constraint-row count, visit count, witness width, affine-map structure, padding, and the cost of the final linear claim. The current prototype also justifies retaining an unpacked candidate for very small components.

Before integrating a hybrid proof format, bind each component's orientation before the relevant challenges, specify the row-first schedule and joint high/low-visit rounds, and handle the two resulting constraint-row weight families in the final linear reduction. In particular, the four y-normalization rounds can share challenges with x's four remaining low-visit cubic rounds; x's packed-row normalization is additional. This experiment establishes the arithmetic kernels and their measured costs, not a soundness proof of that combined construction. No production protocol change is adopted here.

To reproduce after building the explicit binary with `RUSTFLAGS='-C target-cpu=native'`, retain Cargo JSON at `.local/build-final.jsonl`, then run:

```sh
python3 benchmarks/axis-rmfe/run.py /ABSOLUTE/HDD/RESULTS
python3 benchmarks/axis-rmfe/summarize.py /ABSOLUTE/HDD/RESULTS
```

The runner gates on 32 GiB available host memory, caps address space at 24 GiB, freezes the executable/library identified by Cargo, and runs the two cohorts serially. Input paths are explicit in the runner and execution manifest. The dense relation is a rectangular ABC table with sparse selecting matrices, as in the earlier control; it is not a dense coefficient-matrix benchmark.
