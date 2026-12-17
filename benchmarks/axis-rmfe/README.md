# RMFE across constraint rows or component visits

This experiment compares isolated Boolean R1CS reductions before implementing a per-component orientation choice. It does not change the production proof profile, verifier, key or EVM program. Build with the opt-in `axis-bench` feature and the `axis-rmfe-profile` binary. The benchmark uses the pinned backend's polynomial RMFE, credited there to Hashcaster 2.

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

`from_abc_ms` includes orientation-specific layout/encoding, product projection, field-table construction or Boolean materialization, all messages and binds, axis regrouping, and packed-coordinate normalization. It excludes witness generation, input scatter, Boolean affine-map evaluation, independent oracle checks, and independent front-end variant measurements. `from_w_ms` adds measured input scatter and Boolean affine-map evaluation. Both are isolated-kernel timings; commitments, bus/Keccak reduction, matrix/witness consistency, PCS openings and verifier time are outside this experiment.

`y-w` has no `from_abc_ms` because its front end starts at w. Its `from_w_ms` is the sum of directly timed scatter, bit-map cache construction, witness encoding/encoded-map application/layout, and nonlinear reduction/normalization. Allocation and release inside the encoded-map function are included in an enclosing front-end timer. The original bit ABC cache is needed by this normalization implementation and is charged. A future implementation could bind the resulting linear functional directly to w and avoid that cache; this experiment does not assume that improvement.

The actual EVM families are copy-fragment, single scratch declaration, memory growth, PUSH, and trie child-reference decoding, using complete original local frames from the retained nested-success fixture. Repetitions cycle those complete frames and do not assert that they form a new EVM execution. The cyclic-AND control has the same 8,192 rows and deterministic input generator as the earlier dense benchmark.

Every run checks product projection, cubic boundaries, normalization boundaries and terminal equations. Small cases also check every original local equation and compare with an independent direct Boolean multilinear evaluation. Across all modes/counts/repetitions, the final original ABC value must agree. Incorrect product witnesses must violate a reduction boundary, with the local-equation precheck disabled. These are executable arithmetic checks, not a formal soundness theorem or full verifier acceptance.

Native release flags apply to the whole dependency graph; backend workers = 24 and Rayon threads = 48. Timed work is serialized. Fresh compiler-artifact records identify the binary and library used; generated frames/binaries are kept outside Git. Sample medians and ranges are descriptive.
