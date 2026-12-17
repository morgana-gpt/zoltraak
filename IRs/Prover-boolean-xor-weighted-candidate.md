# Weighted scheduling on the Boolean and fixed-XOR baseline

This isolated candidate starts at published main
`0875ad40dcae83a942dd0697ea0762fed63a175c` and adds only the previously reviewed
weighted common-instance scheduling. Its incremental comparison baseline is the
frozen current-main Boolean first-message plus fixed-XOR implementation, rather
than the older original prover. No matrix or topology candidate is included.

The complete [Boolean dispatch and first-message arithmetic](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/verifier/prover/cubic.rs#L157-L222),
bit-mask helpers and [fixed-XOR kernel file](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/kernels/sumcheck.rs#L1-L76)
remain byte-identical to that baseline. A qualifying Boolean first message
returns through its existing specialized path before any weighted plan is
built. The generic Boolean fallback and later dense instance rounds share the
weighted arithmetic body; the dense in-place bind uses disjoint mutable ranges.
Sparse regrouping and other axes keep the original schedule. No row is split,
reordered or renumbered, and the original small-vector fast path remains.

The range helper and independent scheduler oracle match source
`07ccb449c2b67c5894cd87c797675828b1be97ee` exactly. The production delta against
current main is confined to Cubic scheduling and its private range helper; a
separate test module supplies the oracle. No source circuit, verifier, key,
parameter, component ID or protocol definition changes.

Nine native Cubic composition checks pass, including first-message dispatch,
arbitrary field coefficients/weights, nonzero residuals, corner challenges,
dirty padding and every axis state. Both fixed-XOR/donor checks pass, as does
native all-target checking. Correctness oracles use a separate native validation
target with LTO disabled and 16 codegen units; these are not timing builds.
The actual benchmark arm uses the exact current-main tool build command,
profile and dependency cache, without those validation overrides.

Static byte checks, validation commands and source hashes are retained in
`benchmarks/storage-control/boolean-xor-weighted-candidate/`. Both the generic
EVM scaling harness and the five-case storage harness will be frozen against
the same candidate library. Their source files must match the new current-main
baseline exactly; any unavoidable local build fingerprint is recorded.

No proof, key setup or performance measurement is part of this preparation.
The two isolated optimizations' earlier gains are not added or multiplied to
predict this combination. Root will measure actual incremental proof parity,
time, phases and resource counters before deciding whether to adopt it.

## Frozen comparison arms

Both candidate executables are linked from clean, published source
`e2e6400b92182ba04b5747b76905e917df036ecb`. They are retained under
`/home/codex/work/evm-message-proof-artifacts/weighted-boolean-xor/`:

- `candidate-native`: SHA256
  `175dbcbe7840a7837e4b8e1bcd75f170257b65efbb95c93f86f0cb62811c3938`.
- `storage-candidate-native`: SHA256
  `bd820d57c605477c8da9f1cba42ae340853081399431420e652c5971e1d05e62`.

The incremental baselines remain the frozen current-main executables under
`/home/codex/work/lean/.local/integrated-boolean-fixed-xor/`: `baseline-native`
SHA256 `3e137fb113db481b88cf24a52d78584e2b95ada1ffd85ff204e1fd72f1a36ddd`
and `storage-baseline-native` SHA256
`1cd3b4609f80e04eb20226cfd268c72729fedc4fb73b571b6b55340ef089d481`.

The candidate uses the exact baseline Cargo tool command/profile with native
CPU flags, and links the unchanged baseline harness source files. All four
non-RCS library hashes match exactly, including serde_json. The runtime Cargo
fingerprints agree on target, features, profile and rustflags; the retained
differences are local path/dependency metadata. Both complete manifests record
those values rather than hiding the differences.

The build manifest SHA256 is
`536fa459ae4d9315f36385f9d0f58f59fa2667db5437ec4c6a83f39e304a1c03`.
Its zero-proof/key-setup fields describe candidate preparation. Subsequent
measurements are a separate root-coordinated experiment. No frozen historical
arm is rebuilt or overwritten for this comparison.
