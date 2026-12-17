# Boolean first message with fixed XOR reduction

This composition is [integrated on main](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/verifier/prover/cubic.rs#L157-L251). It combines two independently validated implementations without changing the declared program, verifier equations, transcript, security parameters, or dependency revisions. The [actual runtime report](Prover-boolean-fixed-xor-runtime.md) records both measured panels and all 35 exact proof pairs; its timing source is the frozen composition build below.

The Boolean implementation computes only the initial cubic sumcheck message directly from packed operand bits and arbitrary field weights. Its guard requires the original Boolean lookup, no challenges, instance axis zero, and κ = 1; subsequent messages use the original evaluator. The adjacent-product implementation replaces an iterator reduction with eight explicit unreduced XOR terms on the measured AVX2/VPCLMUL path. Other architectures retain the donor call. See the exact composed [Boolean implementation](https://github.com/morgana-gpt/zoltraak/blob/a787a93144ee6c9e63f3708d10d7c472e5ebb2ae/src/verifier/prover/cubic.rs#L157-L251) and [adjacent-product implementation](https://github.com/morgana-gpt/zoltraak/blob/a787a93144ee6c9e63f3708d10d7c472e5ebb2ae/src/kernels/sumcheck.rs#L5-L65).

## Composition and validation

The production diff from main `48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a` contains only `cubic.rs` from Boolean core `82e13b1d29040703e416266ee4b74d65b771ad1f` and `sumcheck.rs` from fixed-XOR core `378b6440f143cdc2bfe003a8228975b193d3159f`. Both files were checked byte for byte against their independently validated cores. No topology-plan, weighted-message, or matrix-evaluation candidate is included.

The previous independent oracle evidence is reused; no oracle or proof was rerun by this child for the composition. The Boolean oracle checks all 64 Boolean pair tuples with arbitrary field weights, odd and dirty tails, guard fallbacks, and later messages/binds. The kernel oracle checks the full field basis, dense high limbs, short and odd inputs against the donor and direct adjacent products. The detailed [Boolean validation](https://github.com/morgana-gpt/zoltraak/blob/3f4ad04bc21076919c0d81d26ad6e076bfe5aafd/IRs/Prover-boolean-first-message.md#L1-L41) and [kernel validation](https://github.com/morgana-gpt/zoltraak/blob/4ff3028f4187c98ec1742b46527fe845c9c97ece/IRs/Prover-adjacent-dot-fixed-xor.md#L1-L47) belong to those separate candidates. The standalone Boolean [runtime report](https://github.com/morgana-gpt/zoltraak/blob/feb852a9adb6e6e5d3061d4d36d23dae1a912719/IRs/Prover-boolean-first-message-runtime.md#L63-L136) does not establish the composed candidate's runtime.

The composed build passed:

- Native TOOL release build, with `RUSTFLAGS='-C target-cpu=native'` applied to dependencies (28.43 s).
- Native `cargo check --locked --all-targets` (33.29 s).
- Generic `cargo check --locked --no-default-features --lib` (9.41 s).

The runtime uses the TOOL lock SHA256 `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`; the root compilation checks use the distinct lock SHA256 `c2c59ca0b3b3fe23e31f3325705e8aa35ac25b35c6973c108d1531f5ad76580b`. The [build manifest](data/boolean-fixed-xor-build.json) records both locks, full compiler fingerprint and link commands. No generated binary or library is committed.

## Frozen measurement artifacts

The e16-derived current-key harness keeps the exact 985-source/998-component key assertion and the expected 445 source visits, 17 Keccak permutations, and 35 public boundary rows per repetition. The generic matched-gas harness is copied exactly from the independently validated `e86e4cf173207cf165eb6d4d465f48829bcce10d` driver. Both executable links use the same composed native library; their complete source/support hashes are in the manifest.

| Artifact | SHA256 |
| --- | --- |
| Current-key extended harness | `34d95a07fbf1dbd367979ee888e13037ca6b320007f1bf47d68c40e510754fe7` |
| Generic matched-gas harness | `2e1e5b5eaa9c5957060636c8bcd950a9c01a3ffb42a6cea996769f156a86965e` |
| Native runtime library | `22b33c9a1f4cbdc61de4db2b2afabf88bc095f95fdb69270905c04a9e403360d` |

All parent-run comparisons must retain the frozen inputs, key, hardware flags, protocol parameters and exact proof-byte comparison. Any source-fold recovery or whole-proof benefit remains a measurement question: independent correctness of the two local changes alone does not control compiler layout effects elsewhere.
