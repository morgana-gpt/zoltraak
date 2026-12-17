# Dedicated 21-by-21-bit integer multiplication

The relation is a < 2²¹, b < 2²¹ and c = a·b as integers, with c < 2⁴². It is not multiplication in K. The only external word ports are a, b and the committed result c. Their dense image payload is 24 bytes per invocation, before padding. When the input operands already exist in the primary witness, the new committed result costs 8 bytes per invocation. No independent carry or partial-product witness is added to the committed execution.

The implementation is a dedicated fixed Boolean circuit proved by a local layered GKR protocol. It does not dispatch 21 addition chiplets or claim that such a dispatch is the final narrow-multiplication design. Each circuit layer has sparse, explicit wiring. A gate is A(x)B(x) + L(x), where A, B and L are homogeneous GF(2)-linear forms on the preceding layer. Circuit intermediates are deterministic evaluations, and the reverse GKR reduction checks them back to the three committed input/result words. They are not free auxiliary values that the prover may choose after challenges.

## Circuit

The first layer forms 441 bit products a_i b_j. They occupy 21 shifted partial-product rows of width 42. Seven carry-save stages reduce the number of summands as 21 → 14 → 10 → 7 → 5 → 4 → 3 → 2. For three summands x, y and z, a stage produces x XOR y XOR z and 2·majority(x,y,z), modulo 2⁴². The majority uses one Boolean product per bit: z XOR ((x XOR z) AND (y XOR z)). Static zero positions and repeated local forms are omitted.

The last layer compares the two remaining summands with the committed product c using derived carries. It emits 42 quadratic residuals and the initial-carry residual. The 42 product bits of c pass linearly through the earlier local layers, so all three raw ports finish at the same invocation point. The source widths of 21, 21 and 42 bits are checked at the final raw-word normalization; high source bits are not silently truncated.

The generated circuit has these exact sizes:

| Layer | Input wires | Output wires | Boolean products |
| --- | ---: | ---: | ---: |
| Partial products | 84 | 483 | 441 |
| Carry-save 1 | 483 | 350 | 147 |
| Carry-save 2 | 350 | 274 | 88 |
| Carry-save 3 | 274 | 217 | 70 |
| Carry-save 4 | 217 | 180 | 51 |
| Carry-save 5 | 180 | 160 | 30 |
| Carry-save 6 | 160 | 139 | 35 |
| Carry-save 7 | 139 | 118 | 34 |
| Final addition residuals | 118 | 43 | 42 |

There are 938 Boolean products in nine nonlinear layers. Affine expressions are not inlined across all stages: the local wiring refers to the immediately preceding state, which bounds each gate's fan-in.

## Local RS64/GKR protocol

For this circuit, the 64 packed coordinates are invocations, rather than the bit positions inside an operand word. This packing is confined to the narrow-multiplication workspace. A claim on a layer consists of a value, 64 low-invocation weights μ_i, an equality point on higher invocation packs and one weight per circuit wire.

At each reverse layer, interpolate the Boolean inputs in each 64-invocation pack on the 64-point subspace S. The claim's weighted sum of the layer's products and linear terms is a polynomial H(T) of degree at most 126. The prover sends its 128 values on S and the neighboring coset L. The verifier first checks Σ_i μ_i H(S_i) against the incoming claim, samples ζ after the message and evaluates the interpolated polynomial at ζ.

This is a nonzero incoming claim. The earlier RS64 message that assumes zero values on S cannot be substituted. Likewise, the high-pack weights of later GKR layers are arbitrary E equality weights, so the optimization that combines 128 packs with fixed Boolean-independent weights cannot be reused unchanged.

A cubic sumcheck binds higher invocation packs and output-wire positions. Its terminal has three values: A, B and L. After those values are fixed, a random combination and the transpose of the public sparse layer wiring produce a claim on the preceding layer. The new low-invocation weights are the 64 interpolation weights at ζ. The prover reuses the existing RS64 interpolation, fold and normalization tables, plus a weighted-message kernel for arbitrary row and pack weights. The dense cubic reducer is shared with the word AND protocol and folds its allocation in place.

After nine layers, six product-sumcheck rounds normalize the remaining low invocation weights. The prover then sends 64 raw bit-slice claims for each of a, b and c. The verifier checks the leaf functional, enforces the 21/21/42 widths and samples fresh port-batching and ring-switch challenges. The ring switch returns three K-word functionals on the original ports, with every port scale inside Φ. The public secondary tiling, universal matrix adjoint and word commitment must still authenticate their sum. No intermediate Boolean wire is exposed as a global K-linear image port.

The circuit uses no nonzero affine constant. A future generic layer with constants must explicitly supply the public live-invocation selector rather than treating zero-padded invocations as real constant-one rows.

## Honest cost limits

The local prover currently retains every packed circuit state. Including its 84 input wires and 43 residual wires, that is exactly 2,048 Boolean coordinates: 256 bytes per invocation when the count is a multiple of 64. This is chiplet working memory, not committed or transported state. Checkpointing or recomputation can reduce it later.

At the largest layer, the baseline operand-fold payload is 362.25 bytes per invocation and the power-of-two-padded cubic table is 512 bytes per padded invocation. During table construction both can be live alongside the packed witness. These figures exclude vector metadata and the three raw word ports. They are estimates from exact shapes, not peak-RSS measurements. The arbitrary-weight message is a correctness baseline; further weighted accumulation and table-layout optimization require measurements.

The local proof stream has 25,776 bytes for counts up to 64 and adds 432 bytes for each additional high-invocation dimension. This includes all nine 128-value messages, cubic rounds, direct leaf messages, low normalization and ring-switch grinding. It does not include the shared word commitment or its opening. The prototype does not yet establish a speedup over the old Boolean backend.

For the memory-cost expression d(n+o), where d = n−o, let m = floor((n+o)/2) and e = (n+o) mod 2. Then d(n+o) = 2dm + ed, with d,m < 2²¹. This uses one 21-by-21 multiplication, shifts, a checked Boolean selector and an integer addition. The source exporter must apply this exact rewrite before using this profile; a 22-bit sum cannot be passed directly as a 21-bit operand.

## Current validation boundary

The fixed circuit was evaluated on 257 exact products. Flipping each of the 42 product bits in each case produces a nonzero residual, for 10,794 changed-output checks. The actual nine-layer protocol currently passes five valid transcript cases at counts 1, 3, 65, 129 and 257, with exact closure on the three raw word arrays. Thirty-five changed-product, range, count and trailing-data controls reject. These are local protocol checks. Complete acceptance additionally requires integration with the authenticated word transport and its shared transcript.
