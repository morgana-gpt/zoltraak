# Prover arithmetic for fixed matrix evaluation

This candidate evaluates the existing authoritative matrix graph with the
prover's field implementation. The graph, source program, serialization,
program identity, verifier, parameters and security tables are unchanged.
Only the prover's `source_contractions` call uses the new entry point.

## Field mapping

Both scalar implementations use K = GF(2)[x]/(x⁶⁴ + x⁴ + x³ + x + 1) and
E = K[y]/(y² + x·y + 1), with the same coefficient order (c₀,c₁).
The mapping is ψ(E.new(c₀,c₁)) = F128.new(c₀,c₁). Conversion copies these
explicit limbs and uses no unsafe reinterpretation. The matching field
specifications are in pinned LeanVM's
[portable verifier arithmetic](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/verifier/src/field.rs#L1-L3)
and [prover arithmetic](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/primitives/src/field/mod.rs#L1-L11).

Addition is coefficientwise XOR; multiplication reduces by the same two
polynomials. Therefore ψ preserves the constants, addition and multiplication
used by graph evaluation. The compiled graph traversal is shared between E
and F128: constants, aliases, splits, sums and suffix weights keep the same
order and dimension checks. Public `evaluate_roots` retains portable E;
`evaluate_prover_roots` converts points/results at its boundary. Existing
symbolic-verifier extraction is unchanged.

The prover F128 implementation selects hardware carryless multiplication when
compiled for a supporting CPU. This removes portable arithmetic from this
prover graph evaluation without omitting any matrix value. Inactive components
still contribute their reconstructed matrix values at off-cube points.

## Validation

The focused validation covers:

* All 128 × 128 basis-vector multiplication pairs, comparing the two independent
  field implementations, including both reduction polynomials.
* Mixed native/Boolean authored-box fixtures, in Ordinary/RMFE profiles and
  native/bit source views, against the old portable-E evaluation and an
  independent sparse-entry contraction.
* The existing sparse off-cube regression.
* The actual frozen EVM key: 910 components, 799,254 nodes, 1,197,586 patches,
  with its unchanged program identity asserted. One independent off-cube probe
  selects the 790 genuinely inactive components; a second selects every
  component. All returned values agree exactly with both oracles.

The [full-key oracle record](data/prover-scalar-full-key-oracle.json) reports
89.17/95.59 ms for the prover arithmetic and 164.55/186.62 ms for portable E at
the two points. These are individual validation-call observations, not
end-to-end proof timings or statistical performance estimates. The sparse
oracles take approximately 1.55/1.71 s.

The native release build and no-prover library compile check pass. The
[build record](data/prover-scalar-build.json) gives exact settings and artifact
hashes. Actual proof-byte parity and proving-time measurements remain pending. The
candidate must verify the same claims with the same key and reproduce the
retained native proof bytes before integration is assessed.
