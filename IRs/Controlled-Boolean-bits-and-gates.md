# Controlled Boolean function bits and indexed gate rows

Measured five-cell run completed against frozen native Rs64. All 25 untraced positive proofs, five exact traced replays, ten emitted false proofs and ten public/trailing controls passed. Full pack-plus-proof medians in cell order were 1,917.476 / 1,917.310 / 2,112.682 / 1,078.179 / 3,724.115 ms. The separate actual 897-component cost probe retains its own scope and result; this controlled family is not an EVM trace. Detailed evidence is retained under benchmarks/word-chiplets/results/2026-12-18-controlled-bg.

The five cells hold 256 ordinary components and one visit per component fixed. An ordinary frame contains three disjoint q-bit rails a, b and c. Indexed row j asserts a[j mod q] AND b[j mod q] = c[j mod q]. Thus ordinary B = 3 C q input bits, G = C R formal Boolean rows and M = 3 G nonzero Boolean affine occurrences. Every declared bit is referenced because q divides R. Each component has no packet ports; one separate one-word public entry supplies the genuine entry receipt.

| Cell | q bits per rail | R rows per component | Ordinary B bits | Formal G rows | M Boolean occurrences |
|---|---:|---:|---:|---:|---:|
| 0 | 1,024 | 4,096 | 786,432 | 1,048,576 | 3,145,728 |
| 1 | 2,048 | 4,096 | 1,572,864 | 1,048,576 | 3,145,728 |
| 2 | 4,096 | 4,096 | 3,145,728 | 1,048,576 | 3,145,728 |
| 3 | 2,048 | 2,048 | 1,572,864 | 524,288 | 1,572,864 |
| 4 | 2,048 | 8,192 | 1,572,864 | 2,097,152 | 6,291,456 |

The center is shared. Cells 0/1/2 vary B at fixed G; cells 3/1/4 vary G at fixed B. The entry adds 64 source bits, one fixed zero native row and one receipt, outside these ordinary B/G/M totals. There are 257 component slots (z = 9); the Boolean row axis is 11, 12 or 13 bits. Primary live words are 12,289, 24,577 or 49,153, below the fixed minimum 65,536-word PCS cube. The actual admitted header, written lanes, row/input axes and proof trailer are recorded rather than inferred solely from this table.

Repeated rows are algebraically redundant: there are C q distinct AND equations, each repeated R/q times at different row coordinates. G therefore measures indexed row work, not independent nonlinear constraints. The raw public RCS Layer preserves those coordinates. The ordinary DSL would deduplicate identical rows during lowering ([lower.rs:169–185](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/dsl/lower.rs#L169-L185)); using it would silently change this experiment. The existing sparse compiler enumerates every indexed row and its three channel maps ([program.rs:214–230](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/program.rs#L214-L230)).

The single witness pattern is deterministic and valid. Per component/word, a and a separate candidate b are mixed from fixed seeds; b is ORed with NOT a, and c = a AND b. Consequently a OR b is all ones in every word, retaining every row pack while avoiding a uniform all-ones witness. Fresh public entry nonces change the commitment and Fiat–Shamir transcript per measured salt. No extra all-zero or N = 64 pattern grid is included.

Setup separately records source construction/serialization, witness generation/local checking, sparse lowering and key preparation/serialization. Primary samples have no tracing subscriber: one warmup plus four fresh measured nonces per cell. Each complete prover timer includes production pack_frames and prove_owned; packing and proof-after-packing are also recorded. Every positive proof must verify. The unchanged full producer includes scatter/maps, commitment, initial OOD, distinguished reductions, common quadratic layer, universal contraction, primary tiling and PCS ([prover/mod.rs:60–120](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/mod.rs#L60-L120)). No local-only proof is substituted.

A separate same-salt traced producer invocation must reproduce the retained full proof bytes and verify. It reports exact singleton root paths, the selected five IOP-root sum, all-root sum and unspanned producer residual. Initial OOD is included among all roots. For that same invocation only, inclusive noncommit/nonPCS time = whole traced producer time minus commitment root minus PCS root = other-root sum plus residual. Traced stages are never subtracted from unsubscribed medians; packing is outside this traced producer scope and remains separately measured.

Each cell also emits full false proofs for a changed result bit and a changed private entry nonce, requiring rejection. A wrong public nonce and a trailing byte are separate verifier controls. The receipt uses the final entry ID 256 explicitly; no compact-index remapping is involved. Valid local and global proof status applies only to this controlled program, with empty ordinary packet sides, not to an EVM execution or reachability claim.

The driver accepts a JSON configuration and a selected cell, with positive C/q/R, q a multiple of 64, q dividing R and checked public source dimensions. The committed configuration is the table above. The measured execution used the frozen native 74f7da4 runtime, System allocator, four backend workers and four Rayon workers under a 24 GiB address-space cap. It compiled only the standalone driver and changed no backend code.

The frozen runner checks every one of the 92 retained library hashes, the source commit, recorded native/PCLMUL flags, System allocator and 4 + 4 worker settings. It compiles only this standalone driver. Each selected cell then runs in a separate attached child with its own warmup and peak RSS; termination/error handling waits for the child before returning. Output must be outside the checkout. The command below ran all five cells in order; each child passed its full gates before the next started. A replay needs a new output path because the runner requires fresh output.

```sh
python3 benchmarks/word-chiplets/controlled_bg_run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/local-quadratic-native-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/controlled-bg-v1 \
  --cell all
```

An alternate reviewed JSON config can be passed with `--config`; `--cell 0` through `--cell 4` selects one coordinate. The Rust driver independently validates the full five-cell cross before executing any selected cell. The runner manifest records exact config/source/executable hashes, each child exit code, process peak RSS and every retained result hash. The recorded driver build, all five child runs and complete positive/negative proof gates passed; all processes were reaped before evidence extraction.
