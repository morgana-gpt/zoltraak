# Keep staged boundaries and remove dense transport coefficients

The [measured staged comparison](../benchmarks/word-chiplets/results/2026-12-18-staged-transport/comparison/README.md) identifies materialization, not the small matrix contraction, as the next target. This is a bounded kernel proposal; no new performance result, shared-round implementation or security change is claimed.

## Measured target and invariants

At 1,048,576 additions, the extra word frontier is 224.19 ms, canonical gathering 27.40 ms, T2 coefficients/rounds 71.02/47.81 ms, T1 coefficients/rounds 52.88/63.59 ms. M coefficients and rounds total about 0.01 ms. Initial frontier/T2 prefix payloads are each 120 MiB, including an 80 MiB E coefficient table; the T1 prefix payload is 72 MiB, including a 48 MiB E coefficient table. These are per-phase initial capacities, not whole-process peaks.

Keep the staged reader, ordinary scalar handoffs, public T2/M/T1 coefficient evaluations, matrix affine/live selectors, paired-K full-E permutation rows and ordinary PCS interface unchanged. First optimize T1/T2 with exactly the same round order and polynomials, requiring byte-identical full proofs. Matrix arithmetic and grinding are not targets.

## Ordinary equality pieces: exact existing kernel

Represent a coefficient as Σ_t s_t eq(p_t, j_low) 1[j_high = base_t], using aligned public pieces. Binding one address bit updates only each piece's scalar. Compute a response by summing each piece's contribution against the **same globally folded witness**, including the witness at a fixed-address piece's sibling. This is precisely the invariant of the old [factored word-product message](https://github.com/morgana-gpt/zoltraak/blob/fa0c27987fed7a46fbdc634f698c7cf941ce03a2/src/verifier/prover/tiles/product.rs#L10-L70) and [piece/witness folding loop](https://github.com/morgana-gpt/zoltraak/blob/fa0c27987fed7a46fbdc634f698c7cf941ce03a2/src/verifier/prover/tiles/product.rs#L67-L107).

Do not prove independent tile products through all rounds: disjoint supports can overlap after interpolation, and Σ_t Ã_t(z)W̃_t(z) is then different from (Σ_t Ã_t(z))W̃(z). The old message kernel retains the shared folded witness and therefore the required cross terms.

Expose the existing ordinary piece/message reducer through a shared internal helper. Add a first-response variant on K words using base-extension dot products, then bind K pairs directly into P/2 E values. Cache only small low equality tables (the existing kernel uses at most 1,024 entries per distinct low factor pattern) and high row weights. Later responses use the existing E witness reducer and reusable scratch. Fixed-address singletons and odd live prefixes keep their zero siblings.

## T1 adaptation

T1 has one equality piece per primary tile. Its free point is the tile's low visit coordinates followed by its low source-column coordinates; component selection and fixed high source-visit/column selectors are in its scalar, and compact placement is its base. This is the same public coefficient used by the staged reader.

Build O(t1) pieces instead of P E coefficients. Compute the first quadratic response directly from the compact K words, then use P/2 E data values plus reusable smaller scratch. This removes the 48 MiB coefficient table and its construction in the matched large fixture. It does not remove the O(P) witness reduction or guarantee a particular time saving. First require exact proof-byte equality at empty/ragged/singleton/overlapping-selector boundaries and all retained complete cases.

## T2 adaptation

For each canonical (component,image row), build one ordinary equality piece for every routing tile/query that contributes to that row. A piece's free point is the port query's low visit prefix; its scale is the transport batch times the fixed dense-address selector, and its base is the source visit start. During visit rounds, sum these factored response kernels across rows. After visits collapse, retain the existing small row/component phases.

Read each canonical row through its chosen D invocation's public dyadic segments for the first response and K-to-E bind. Each non-singleton segment is pair-aligned; the final odd word pairs with zero. Write the first E fold directly at the canonical visit offset. This avoids both the separate canonical K copy and the full T2 E coefficient arrays. Release D after all first row binds. Later witness folds remain shared within each canonical row; coefficient pieces stay implicit. Short piece siblings must still read the same row's actual folded data.

For the large fixture this targets the 40 MiB canonical copy plus the 80 MiB coefficient table, while retaining about 40 MiB of first-fold E row data. Temporary memory includes the original D buffers until that first binding completes. The frontier may still dominate process RSS until it is optimized; these phase savings are not a whole-process peak-memory promise.

## Ring frontier: exact implicit response direction

A ring port has Q(u) = Φ(α eq(r,u)), with outer family batch outside Φ. For the first record bit, write u = (b,h). On full pairs, Q(0,h) = Φ(α(1+r₀)eq(r_high,h)) and Q(0,h) + Q(1,h) = Φ(α eq(r_high,h)). Therefore the constant and quadratic response coefficients can be computed from packed K words via 64 ordinary bit-column projections: for K words Z(h), Σ_h Φ(a eq(r_high,h))Z(h) = Σ_i X^i Φ(a Σ_h eq(r_high,h)bit_i Z(h)). Apply Φ to 64 projected slices, rather than separately to every word weight.

Use even words for the constant coefficient and even XOR odd words for the quadratic coefficient. Input port scales stay inside Φ; any E mixture of data words stays outside Φ. The current frontier truncates Q to the live prefix. For an odd N, its last missing odd coefficient is zero, so the quadratic response needs the explicit correction Φ(α r₀ eq(r_high,(N−1)/2))D[N−1]. Dropping this correction would change the polynomial. Higher-domain zero selectors remain explicit.

After a first challenge s, the data become E-valued. One cannot continue applying the K-word identity to their E mixture. Retain a small public window of original packed-K blocks with the sampled interpolation coefficients outside Φ, or materialize only the already reduced data. The public additive coefficient update on a full pair is Ψ(v) = Φ(α(1+r₀)v) + s Φ(α v). Its Frobenius coefficients can be updated directly; prefix corrections become explicit supported point terms. This is not Φ applied to an interpolated equality value off cube.

The old [packed bit-column projection engine](https://github.com/morgana-gpt/zoltraak/blob/fa0c27987fed7a46fbdc634f698c7cf941ce03a2/src/verifier/prover/tiles/slices.rs#L30-L105) and existing RS64 normalization kernels are appropriate primitives to inspect/reuse. A small low-window projection can keep K data packed through several rounds, then materialize only N/2^b E records. The window, support rules and scratch estimates must be chosen from public dimensions, and validated against the exact current polynomial before claiming a speedup.

For eventual shared native/ring rounds, expose FieldMul before its high-record sumcheck and expose the ring terminal at the same high-record axes. Boolean RS64's 64 packed bit positions are not those record axes. Use the established high/low transition barrier and full degree-three envelope, with fresh transition mixing. Do not commute a native high-point factor or an E data interpolation coefficient through Φ. This removes the extra standalone frontier only when the actual scheduler is implemented; T1/T2 kernel improvements can land independently and remain transcript-neutral.

## Proposed implementation order

1. Extract/reuse the existing factored word-product kernel; add its packed-K first response. Adapt T1, preserving the current staged proof bytes.
2. Adapt T2 visit prefixes to the same helper and direct D-segment first binding, again requiring byte equality and keeping the cheap separate verifier.
3. Build the packed ring response state with explicit ragged-prefix corrections and E mixtures; compare each full polynomial with the current coefficient-table reference. Then connect it to the native common schedule under a separately keyed format.
4. Rerun only the retained matched homogeneous and fragmented fixtures after these bounded changes. Report phase and complete prover/verifier/RSS results, including regressions; do not tune M or weaken security.
