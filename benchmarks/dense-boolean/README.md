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

The [full numeric result](result.json), [all timing samples and proof hashes](samples.csv), [build](build-manifest.json) and [execution manifest](root-manifest.json) retain the evidence. Production remains unchanged.

## Results

All twenty timed/warm-up proofs verify. Both separate incorrect-product proofs reject. Source bytes and checksums over every generated frame match across profiles. Every profile/size produces identical proof bytes across its repetitions. Preflight runs are separate and not pooled into the following samples. Each table entry is a median of three rotated post-initialization samples; first large allocations remain in those samples.

| Boolean row-instances | Ordinary common ms [range] | Rmfe16 common ms [range] | Speedup |
| ---: | ---: | ---: | ---: |
| 150,061,056 | 325.3 [319.2–455.6] | 106.4 [105.8–191.9] | 3.06× |
| 300,130,304 | 839.5 [823.4–839.8] | 263.8 [257.8–324.6] | 3.18× |
| 600,260,608 | 1545.5 [1520.9–1588.7] | 563.7 [553.2–620.2] | 2.74× |

The arithmetic passes scale approximately with logical area. Message construction is 240.6 / 478.0 / 896.9 ms Ordinary and 30.1 / 58.6 / 115.2 ms Rmfe16: relative times 1 / 1.99 / 3.73 and 1 / 1.95 / 3.83 for almost exactly 1 / 2 / 4 work. Ordinary binds are 72.0 / 141.3 / 279.6 ms; Rmfe16 binds are 19.0 / 36.8 / 70.5 ms. The largest case's message construction is 7.79× faster with Rmfe16.

Inclusive stage scaling is less smooth: Ordinary ratios are 1 / 2.58 / 4.75, and Rmfe16 ratios 1 / 2.48 / 5.30. The measured size effect is concentrated in the row-regrouping/buffer-release span: 8.5 / 210.1 / 350.2 ms Ordinary and 2.2 / 67.7 / 179.3 ms Rmfe16. That timer includes grouping, moving entries and releasing old buffers; this run does not separate allocator/syscall cost from those operations or establish the cause of the size effect. Kernel arithmetic does not show a large constant floor, but the stage total is not a clean proportional curve. All sample ranges are retained.

At the largest case, Rmfe16 preparation is 183.2 ms: embedding 16.0 ms, product projection 85.4 ms and field-table construction 81.2 ms. Low-coordinate normalization is 14.5 ms, with the full finalization 14.5 ms as well. These costs are included in the 563.7 ms common-stage median, not excluded to obtain a kernel-only speedup. Ordinary's packed-ABC materialization is 140.5 ms inside its 279.6 ms binds. Phase medians are computed independently and need not add to the median parent.

Complete-prover medians (also excluding generation/setup/packing/cloning/verification) are 442.8 / 1,084.4 / 2,044.9 ms Ordinary versus 245.6 / 515.4 / 1,110.1 ms Rmfe16. Those include commitment, matrix binding and PCS opening and are not the isolated nonlinear-round metric. Key preparation is about 31 ms in each mode. Peak cumulative process RSS is 4.66 GiB Ordinary and 3.19 GiB Rmfe16, across all retained packed workloads and samples; it is not a per-case allocation measurement.

For context, the earlier full EVM profile at nearly the same 600M Boolean row-instances measured 979 ms Boolean messages and 1,778 ms common stage. The synthetic Ordinary control is of the same scale (897 / 1,545 ms). They have different layouts, matrices, bus traffic and separate builds/runs, so this is a qualitative reference, not a paired EVM speedup comparison. The experiment demonstrates the packed backend on this synthetic relation; it does not measure an EVM Rmfe16 integration or justify applying its speedup factor to EVM wholesale.

No production optimization is adopted. The benchmark and additional timer scopes remain on the experiment branch.
