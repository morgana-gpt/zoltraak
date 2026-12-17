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
