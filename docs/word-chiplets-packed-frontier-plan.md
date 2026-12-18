# A transcript-neutral first packed word-frontier response

The [implicit T1/T2 comparison](../benchmarks/word-chiplets/results/2026-12-18-implicit-tiles-comparison/README.md) leaves about 227 ms in the extra local-word frontier on 1,048,576 additions. This proposal changes that prover kernel only. It keeps the staged verifier, quadratic response sequence, port claims, T2/M/T1 phases and security/grinding unchanged. It is not the later common native/ring round scheduler.

## Existing boundary and proposed API

The current [frontier builds a full E coefficient table and copies each K port before reducing](https://github.com/morgana-gpt/zoltraak/blob/4bc1c6205fd26274fea6fa296c3a8b41363bceeb/src/word_chiplets/staged.rs#L401-L439). Replace its first step with a private `PackedFrontierPort` borrowing one raw D port and the matching public point/additive terms. `first_coefficients()` returns the constant and quadratic coefficients without those tables. After the parent emits the aggregate response and samples s, `bind_first(s)` returns the existing field `Pair` with only ceil(N/2) data and coefficient values. Existing remaining rounds then run unchanged.

The full quadratic is (q0, current_claim + q2, q2), in characteristic two. The incoming claim is already fixed; this reconstructs the same omitted linear coefficient as the present serializer. A later common scheduler can consume that full polynomial, but this first implementation does not claim shared operation-checking rounds.

Ignore empty ports and retain the existing direct scalar case when the common record width is zero. A shorter original coefficient point is extended with fixed-zero coordinates on the common record cube; live-prefix truncation remains explicit. Separate ports remain separate tables even when their record challenges coincide.

## Ring coefficients from packed K projections

Consider one additive term with Q(u) = Φ(α eq(p,u)) for u < N and Q(u) = 0 afterward; its outer family batch is kept outside Φ. Write u = (b,h). Prepare packed projections S_even[i] = Σ_h eq(p_high,h) bit_i D(2h) and S_odd[i] = Σ_h eq(p_high,h) bit_i D(2h+1), including a zero missing odd word.

Then q0 = Σ_i X^i Φ(α(1+p0)S_even[i]). On full pairs, q2 = Σ_i X^i Φ(α(S_even[i]+S_odd[i])). If N is odd, add Φ(α p0 eq(p_high,(N−1)/2))D(N−1) to q2. This last term is required because the truncated coefficient of the missing odd word is zero. Restore the outer family batch on the complete contribution.

The existing [interleaved bit-column fold](https://github.com/morgana-gpt/zoltraak/blob/4bc1c6205fd26274fea6fa296c3a8b41363bceeb/src/kernels/packed/column_fold.rs#L136-L174) supports two lanes and zero-fills a partial tail. It can obtain the two 64-slice projections from the original contiguous port words without an even/odd copy. Factor the remaining equality point into a small low map and high block weights as in the existing projection engines. High equality weights multiply the bit slices **before** applying Φ. Input α and 1+p0 remain inside Φ; data interpolation coefficients and outer batches remain outside it.

Ordinary point terms use the already validated packed ordinary-equality response, with dyadic pieces representing the truncated live prefix. They do not require a ring map.

## Exact half-sized coefficient update

After the first common challenge s, on full pairs the coefficient function is Ψ(v) = Φ(α(1+p0)v) + s·Φ(αv), evaluated at v = eq(p_high,h). Build a deterministic 128-coordinate/nibble lookup for this public GF(2)-linear map; those coordinate images are not RS64 fixed packing weights or new challenges. Apply it to only ceil(N/2) equality values.

For odd N, add the coefficient correction s·Φ(α p0 eq(p_high,(N−1)/2)) at the last half-table entry. This yields precisely Q(2h) + s(Q(2h)+Q(2h+1)) for the original truncated Q. Sum all matching terms on a port. An ordinary point term has update scale·(1+p0+s)eq(p_high,h), with the analogous odd correction scale·s·p0·eq(p_high,last).

Data bind directly from the original K port as D′(h) = D(2h) + s(D(2h)+D(2h+1)), into E. Subsequent rounds may use the current field Pair reducer. Do not treat D′ as a K word and do not replace Ψ(v) by Φ(α(1+p0+s)v): that would move s through a merely GF(2)-linear map.

## Buffers, validation and next boundary

Before the first challenge, keep borrowed K ports, small equality/projection maps and 128 output slices per distinct point. Afterward, keep one half-sized E data table and one half-sized E coefficient table per port. This reduces their nominal initial payload from 24N to about 16N bytes and removes the original K copy, but D itself remains live for T2. A temporary half-sized equality table may be built one term/point at a time. Actual process RSS must be measured; no whole-process memory reduction is assumed.

Require byte equality on the 20 short plus four retained large staged fixtures, the two legacy streams, ordinary point-only buses, mixed native/ring ports, unequal live counts, and odd prefixes 1/3/63/65/129. Keep the four generated complete false-proof and 80 malformed/trailing controls. Only then rerun the same four-fixture baseline/candidate measurements; do not tune matrix arithmetic or grinding.

A later small packed window or shared native/ring scheduler can avoid materializing further data. That needs an explicit state for E mixtures of original K blocks and the existing high/low phase barrier. It is a separate change; no native high-point factor may be silently moved through Φ.
