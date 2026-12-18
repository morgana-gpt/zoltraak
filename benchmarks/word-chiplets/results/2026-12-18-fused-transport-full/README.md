# Fused local-functional and secondary-tiling gate

The opt-in fused transport passes its complete executable gate. It proves the routed functional directly against the canonical image table, then authenticates the resulting image evaluation through the existing affine matrix, primary tiling and WHIR opening. No default mode or security/grinding setting changed. Performance has not been measured in this report.

The [new constructor](https://github.com/morgana-gpt/zoltraak/blob/927737472bef8ffd87de896646561da688e4606c/src/word_chiplets/protocol.rs#L395-L407) binds the distinct format into the public context before the primary word commitment. Local family targets remain independently bound. A fresh scalar combines the ordinary native aggregate with the whole additive/mixed aggregate; an individual mixed local claim is never split. Both K lanes of full-E permutation claims are retained.

The [reader](https://github.com/morgana-gpt/zoltraak/blob/927737472bef8ffd87de896646561da688e4606c/src/word_chiplets/staged.rs#L455-L489) checks Σ Q·Y = target, where Q is the exact Boolean-cube pullback T2ᵀq. One degree-two sumcheck binds visit, row and component axes and ends at target = Q̃(z)·Ỹ(z). Public evaluation uses the correct Frobenius multilinear expression; high dense-address selectors remain inside the additive input scale. The [mandatory existing suffix](https://github.com/morgana-gpt/zoltraak/blob/927737472bef8ffd87de896646561da688e4606c/src/word_chiplets/staged.rs#L552-L576) subtracts masked affine image constants, reduces the matrix claim, then reduces T1 and opens the committed word table. Even a zero routed coefficient does not bypass that suffix.

The gate records:

| Scope | Accepted or unchanged | Rejected |
|---|---:|---:|
| New keyed complete WordProgram proofs | 17 | 15 generated false arithmetic/tuple/midpoint proofs |
| Same fixtures under previous staged mode | 17 | 34 cross-mode proof/key checks |
| New keyed malformed/trailing controls | — | 68 |
| Generic long-selector transport, without opcode semantics | 8 | 21 generated false scalar/slice claims, 8 trailing proofs |
| Zero routed coefficient, nonzero canonical image | 1 | 1 targeted terminal-image mutation |
| Empty generic statement with nonzero target | — | 3 producer errors, counted separately from false proofs |
| Retained old formats | 20 short + 4 large staged streams and 2 legacy anchors byte-identical | 80 malformed/trailing and 4 generated false proofs |

The complete program cases include empty and singleton programs, native-only FieldMul, nonunit matrix coefficients and affine constants, unused source columns, odd/ragged prefixes, ADD/AND source reuse through distinct declared image rows, fragmented mixed families, full-E permutation with empty/equal/unequal sides and public boundaries, and specialized Keccak's mixed ordinary/additive terminal claim. Counts include 0, 1, 3, 65 and 129. The independent [mathematical gate](../2026-12-18-fused-transport-math/README.md) covers arbitrary E128 data, general Frobenius maps, every full polynomial and global folded-row snapshot.

The zero-coefficient control [locates and changes the terminal image scalar](https://github.com/morgana-gpt/zoltraak/blob/927737472bef8ffd87de896646561da688e4606c/benchmarks/word-chiplets/fused_transport_check.rs#L180-L207). Q is identically zero, so the product equation still holds after the change; the complete transport rejects through its required suffix. This is stronger than a random proof-byte mutation.

This first implementation materializes one E128 coefficient prefix and one E128 image prefix per live canonical row. It keeps [one globally folded row](https://github.com/morgana-gpt/zoltraak/blob/927737472bef8ffd87de896646561da688e4606c/src/word_chiplets/fused_prefix.rs#L123-L180), with sparse row/component folding after visit projection. It does not allocate component × maximum-visits rectangles or create per-source additive PCS maps. It also does not yet retain K words through the first fused bind or use an implicit coefficient kernel. Public verifier evaluation traverses routing descriptors and Frobenius terms; constant scalar handoffs alone do not establish logarithmic verifier time for arbitrary public plans. No witness-size hint is added.

For the established skewed ADD/AND layout, fused transport uses 18 visit + 3 row + 9 component = 30 degree-two rounds, followed by the unchanged 11 matrix and 21 T1 rounds: 62 instead of staged mode's 80. Challenges remain E128. Degree-two rounds require no additional grinding at the pinned 125-bit per-round target. The sumcheck-only union bound is at most 124/2¹²⁸; native/ring aggregate batching adds its own at-most 1/2¹²⁸ conditional error term. Upstream local checks, family batching and WHIR have separate budgets. This is not an end-to-end 125-bit or 128-bit security claim.

The optimized producer build and verifier-only consumer check pass. The latter uses an isolated dependency consumer because the root's dev dependency points at an ungenerated local witness crate. A draft harness initially attempted to clone the non-Clone WordProgram; it was corrected to construct each deterministic fixture twice before the recorded gate. No compiled protocol or mathematical check failed.

[baseline-manifest.json](baseline-manifest.json), [baseline-checks.json](baseline-checks.json), [keyed-manifest.json](keyed-manifest.json), [keyed-checks.json](keyed-checks.json), [keyed-run.log](keyed-run.log) and [runtime-manifest.json](runtime-manifest.json) retain source/dependency hashes, commands, proof hashes and exact results. The producer library was compiled from `81eaa7a`; harness source is `9277374`. Four native and four Rayon workers, the System allocator and a 24 GiB external process cap were used. Native binaries/proofs remain under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fused-transport-v1` and are not committed. This is an executable implementation/check gate; no new formal Lean correctness proof or EVM-equivalence claim is made.
