# Dense Boolean-R1CS nonlinear reduction benchmark

This synthetic control isolates the actual common Boolean-R1CS reduction from EVM resource management, trie authentication and Keccak. It uses full generated proofs and the real verifier; the primary timing is the common reduction, separate from commitment, matrix/witness consistency and PCS opening. This is a benchmark, not an EVM program or a new prover optimization.

## Relation and workload

One work component has R = 8,192 nonlinear rows. For instance i and row j its Boolean variables satisfy zᵢ[j] = xᵢ[j] AND xᵢ[(j+1) mod R]. A frame holds R input bits followed by R output bits, packed in 256 machine words. Deterministic mixed input words provide dense evaluated ABC tables. Each coefficient matrix selects individual wires; **dense refers to the rectangular row-by-instance table, not a dense coefficient matrix**. A second zero-row component consumes the single entry receipt. There is no RAM/KV/trie workload, no Keccak and no per-work-frame port traffic.

At 18,318 / 36,637 / 73,274 instances, the logical areas are 150,061,056 / 300,130,304 / 600,260,608 Boolean row-instances. They match the EVM control's 512 / 1,024 / 2,048-copy areas within 0.004%; the largest differs by 4,096 row-instances (0.0007%). Synthetic input/output axes are 14/13, and its largest instance axis is 17, matching the EVM axes. The component axis is only one bit and every row has the same instance count; the EVM layout has many components and unequal counts. Equal area therefore does not imply identical cache, allocation or scheduling behavior.

## Comparison

Ordinary and Rmfe16 use the identical synthetic RCS and deterministic witness generator. A recorded noncryptographic checksum over every frame helps detect accidental input differences; it is not a cryptographic binding. Rmfe16 groups sixteen Boolean instances and uses its real projection and low-coordinate normalization protocol. Its changed profile/key/proof is expected; the underlying relation and witnesses remain the same. Chunk 8, x/y maxima 24, z maximum 16, protocol 14 and inverse-rate log 1 remain fixed.

Each mode runs in a fresh process with a 256-instance cold warm-up, then three rotated samples per size. Source construction, frame generation/checksum, packing, packed-buffer cloning, key setup and verification are outside prove_ms. The inclusive common-stage timer includes capture/materialization or RMFE embedding, product projection, grouped field tables and normalization. Message/bind subspans are also retained, but cannot alone represent total packed-protocol cost. Fine-grained instrumentation is inherited from the common-layer diagnostic, with three additional coarse RMFE preparation spans; no arithmetic is changed.

Every measured proof must verify and use the expected backend-specific spans. The warm-up's concrete local equations are independently evaluated before packing. A separate small proof with one incorrect product output must reject; that sanity run is outside the samples. Identical-input repetitions must have identical proof bytes within each profile/size. Source JSON and all-frame checksums are compared across profiles. Raw data retains every sample; three samples are descriptive, not confidence intervals.

Use the explicit Cargo target `dense-boolean-profile` in `tools/evm-message-proof/Cargo.toml`, with native release flags across dependencies. Record Cargo's actual compiler artifacts, not a guessed rlib name. Runs use 24 backend workers and 48 Rayon threads, serialized under a 24 GiB address-space ceiling after checking at least 32 GiB available host memory. Generated source, binaries, witnesses and proofs remain on HDD outside Git.

```sh
RUSTFLAGS='-C target-cpu=native' cargo build --release --locked \
  --manifest-path tools/evm-message-proof/Cargo.toml --bin dense-boolean-profile
RAYON_NUM_THREADS=48 dense-boolean-profile ordinary ORDINARY_RESULTS
RAYON_NUM_THREADS=48 dense-boolean-profile rmfe16 RMFE_RESULTS
```

Measured results will be attached after both runs. Production remains unchanged.
