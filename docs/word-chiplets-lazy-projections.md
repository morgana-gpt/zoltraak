# Projection images after direct PCS basis selection

The direct prover has two representations of the same committed-word functional q: a sparse basis and an identity basis. Their selection uses the public source-point geometry. Only the sparse representation consumes the 128 coordinate images of each additive map. The identity representation uses the ordinary dense coefficient prefix and direct witness-coordinate projections instead.

## Construction order

Construct the Frobenius coefficients and affine constant without computing projection images. Run the unchanged public geometry selection. For identity selection, retain this coefficient-only descriptor and the existing dense pullback. For sparse selection, reconstruct the full descriptor with its projection images before opening. The verifier always needs only the coefficient descriptor.

The sparse case therefore traverses the descriptor twice. This experiment trades that additional preparation for sparse selections for avoiding unused map computations in fragmented identity cases. It does not change the selection criterion, targets, coefficient polynomial, transcript or proof format. The zero-filled coordinate-image array still occupies storage in a prover-enabled descriptor; no removal of that allocation is claimed.

The [candidate implementation](https://github.com/morgana-gpt/zoltraak/blob/959a16f84aeaf8bedc08e7632c4390a9f1cfccc4/src/word_chiplets/protocol.rs#L518-L554) is isolated on the experimental lazy-projections branch. Runtime validation and measured comparison are recorded separately; this construction description alone is not a performance claim.
