# Heterogeneous cold-once Boolean geometry calibration

This is one bounded synthetic calibration, not execution of the EVM catalogue and not a prediction of a block or transaction time. It uses the exact per-source Boolean row counts from inventory `c67c0abe40026a778d02544411d13f06281e5b55`, after excluding its 33 documented ordinary helpers without callers. Native rows, real affine matrix density, resource traffic and distinguished Keccak adapters are not reproduced.

The nominal population is 364 ordinary sources and 655,888 Boolean rows. Twelve sources have zero Boolean rows, leaving 352 active synthetic AND bodies. Each body is visited once. The shape generator lists every omitted name and records all original 415 catalogue positions. It constructs 63 empty, count-zero placeholder components at the excluded or zero-row positions, with no tensor entries, subcircuits, frames or visits. A minimal public entry is appended at slot 415. This preserves input-catalogue component indices, not the complete real stock-wrapper or adapter layout.

The RCS authoring front end rejects zero-width definitions. The driver therefore lowers the 352 valid nonempty AND bodies, remaps their public `SparseProgram` tensor entries into the original indices, and adds genuinely empty sparse placeholders. It also rewrites the generated public receipt's embedded ID at its exact affine coordinate from compact ID 352 to ID 415, asserting exactly one such rewrite. It checks every original active index and row count, placeholder emptiness, and entry slot 415. Compilation, prover stages and verification use the unmodified frozen library.

Each R-row synthetic body has ceil(R / 64) independent input triples and exactly R Boolean AND constraints. The final group's unused bits are zero. The whole frame contains 31,387 words including the one-word public entry; allocated ABC data is 655,888 row-packs, or 15,741,312 bytes. These are construction expectations checked by the driver. Actual component, row, instance, input and commitment geometry is recorded from the compiled key and proof rather than inferred solely from this sum.

Only two patterns are run:

- All-zero ABC: all AND operands/results zero; production zero-row elision remains active.
- All-retained one-live-lane: every actual bit-row has a = b = c = 1 in the single live instance, and its other 63 lanes are zero. Every row-pack survives zero-row elision.

Each pattern gets one warmup and four fresh-context primary samples without a tracing subscriber. Source construction/serialization, key construction/serialization, witness generation, frame packing, proving and verification are recorded separately. One separate traced same-salt diagnostic must produce byte-identical proof bytes and verify; all span paths and fields are retained. Traced stage times are not the unsubscribed wall-time medians. One fresh false-result proof and one changed-public-receipt check must reject.

Run from the checked-out source after making the pinned inventory Git object available:

```sh
git fetch upstream c67c0abe40026a778d02544411d13f06281e5b55
python3 benchmarks/word-chiplets/heterogeneous_pad_run.py \
  --runtime-manifest /path/to/local-quadratic-native-v1/runtime-manifest.json \
  --output /fresh/artifact/path
```

The runner verifies frozen library hashes, compiles only this small driver, and runs four native workers plus four Rayon workers under a 24 GiB address-space cap. It handles SIGTERM/KeyboardInterrupt by terminating and reaping its child. No backend rebuild is performed. Generated frames, proofs and raw reports remain outside Git. A source checkpoint precedes the measured run; there are no measured results in this initial checkpoint.
