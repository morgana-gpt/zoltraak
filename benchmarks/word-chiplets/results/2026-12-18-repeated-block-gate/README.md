# Repeated-block transport: complete proof gate

The opt-in repeated-block mode passed its first complete proof and compatibility gate. **This report contains no matched performance result and no succinct-verifier claim.** The compiled source is `2d557e184eabe928587c70f8411b6f1dd08aa0a6`; the final control driver is `eab13044470145e7543aa366c832547135fbb80b`. The actual Cargo graph was frozen as 92 hash-checked libraries.

| Check | Result |
| --- | ---: |
| Repeated-block complete valid proofs | 28 accepted |
| Generated false arithmetic, bus or Keccak proofs | 14 rejected |
| Corrupt or trailing proof controls | 100 rejected |
| Cross-mode proof/key controls | 2 rejected |
| Incompatible transport-selector controls | 5 rejected |
| Changed public map/count or exact tuple arity | 4 rejected |
| Repeated selector idempotence | Same proof bytes |
| No-prover consumer feature check | Passed |

The fixtures include zero and odd visits, few/many source partitions, nonunit K coefficients, affine constants, repeated values, ADD/AND/FieldMul, both masks, Narrow21 and CodeByte. An active constant-only field source with zero physical source words also passes. Mandatory tuple matching includes empty and unequal sides with a public boundary, full-E challenges represented by both K lanes, and a one-word versus two-word-with-zero-suffix schema mismatch. LE/BE Keccak includes all 75 input/midpoint/output words, a declared but unvisited BE family, and a 513-call BE batch. These are relation/boundary tests; they do not establish whole-EVM execution semantics. The [fixtures and rejection controls](https://github.com/morgana-gpt/zoltraak/blob/eab13044470145e7543aa366c832547135fbb80b/benchmarks/word-chiplets/repeated_blocks_check.rs#L322-L526) are published.

Existing formats remain intact:

| Retained comparator | Exact streams |
| --- | ---: |
| Short staged proofs | 20 |
| Large staged proofs | 4 |
| Legacy direct/factored anchors | 2 |
| Fused valid/false/corrupt streams | 63 |
| BE valid/false streams | 18 |
| LE and permutation-side-17 streams | 12 |

The four large staged and two legacy anchors are checked by the retained staged driver in memory. The other comparisons use the retained proof files. The no-prover check used an isolated consumer with `default-features = false, features = ["word-chiplets"]`; it is a compile check, **not a claim that a portable full-proof verifier executable was run**. The initial root-workspace check could not resolve its absent generated dev dependency `.local/witness`; the isolated consumer avoids that unrelated dependency. The successful consumer log hash is retained in [validation.json](validation.json).

## What this prototype executes

`WordProgram::new(...)? .with_repeated_blocks()?` selects a distinct key/domain before commitment and rejects conflicting transport flags. See the [selector and guards](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/protocol.rs#L404-L443).

The primary table is component-major, then visit-major, then contiguous word-major. One compact repeated block per source invocation writes the existing port-major chiplet arrays directly. The map stores a small affine row directory and public source/target strides; it never stores the replicated matrix. Constants apply only to live calls. The [block addresses](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/repeated_transport.rs#L133-L176), [packing and direct final-port writer](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/repeated_transport.rs#L187-L222) implement this path. No dyadic primary/secondary layouts or source-base tile lookups execute in repeated prove/verify/profile paths. The old constructor still performs its historical dyadic admission while preparing the key; key preparation must be reported separately.

Local chiplet protocols, grinds, challenge field and the existing final word-session sumcheck/PCS remain unchanged. The witness is committed before permutation challenges; the execution map is then rebuilt with the existing exact paired-K projections. See the [commit/challenge/materialization order](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/protocol.rs#L509-L550).

The verifier deliberately enumerates dense chiplet coefficients and the exact map adjoint, then evaluates its zero-extended coefficient MLE. It does not receive a witness-sized coefficient hint. The [repeated verifier branch](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/protocol.rs#L990-L1007) subtracts the public affine term in characteristic two by adding it to the target once.

## Costs and limits to retain in comparison

- Both dyadic and repeated layouts store exactly Σ width × visits live primary words, plus the existing empty-table dummy word. There is no primary-word-count saving claim.
- The description is compact. This verifier still has work and temporary arrays proportional to live replicated entries/words. No logarithmic-verifier claim is made.
- Prover-feature adjoint evaluation uses native F128 arithmetic, with temporary flattened image weights and native/portable source-weight conversion vectors. The existing full-primary closing sumcheck still allocates its tables. See the [adjoint implementation](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/repeated_transport.rs#L224-L263).
- The final small repeated control process peaked at 24,212 KiB RSS. Its largest batch is 513 Keccak calls; this is **not** a large-workload memory estimate.
- In the retained profile schema, `matrix_and_secondary_tiling_ms` measures direct repeated-map materialization in this mode. It does not mean a dyadic secondary tiling was constructed.
- Existing registry, source and accelerator capacity limits remain unchanged. No auto-selection or default change is made.

## Evidence and replay

Canonical local artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/repeated-block-transport-v1`. [runtime-manifest.json](runtime-manifest.json) binds the exact compiled libraries; [controls.json](controls.json) records commands, proof hashes and bounded child RSS; [validation.json](validation.json) records the separate compatibility comparisons and verifier-feature result. Generated proof bytes and binaries remain outside Git.

The [published controller](https://github.com/morgana-gpt/zoltraak/blob/eab13044470145e7543aa366c832547135fbb80b/benchmarks/word-chiplets/repeated_blocks_check_run.py#L1-L100) compiles the small drivers against a frozen actual Cargo graph and replays the gate. It terminates and waits for an active child on interruption. Run it with a runtime manifest and a fresh output directory. The release library used `RUSTFLAGS='-C target-cpu=native'`, four Cargo jobs, the locked `tools/evm-message-proof/Cargo.toml` workspace, and `--release --bin word-transport-proof --features experimental-word-chiplets`. Native controls used System allocation, four backend workers, four Rayon workers and a 24 GiB address-space cap.
