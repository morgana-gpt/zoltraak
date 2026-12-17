# Native Keccak proving baseline

The fixed known-component benchmark proves 6,144 complete Keccak-f[1600] calls in 89.405 ms with 24 backend workers. Its paired 11-round prefix takes 37.656 ms. These correspond to about 68.7 thousand calls/s for the complete proof and 163 thousand calls/s when normalized to the prefix span alone. The latter excludes the base round and the rest of the proof. Neither number measures raw CPU permutation execution.

This is a baseline for the existing proving design, not a new Keccak implementation. No EVM opcode, precompile, relation, or backend algorithm changes in this slice.

## Fixed program and public statement

One fixed key contains three components:

1. Entry 0 consumes the ordinary zero-argument entry receipt. Its one unused backing word is the existing backend minimum.
2. Endpoint 1 has 51 native words: a row address, 25 input lanes and 25 expected output lanes. It consumes public read-once `[2,address,input25,expected25]` and produces ordinary call `[0,2,input25,expected25]`. The ports bind every word; its single field row is identically zero.
3. Component 2 is the existing callable Keccak-f[1600] component. Its 50-word frame contains output25 followed by input25. Packing adds 25 private midpoint lanes.

The statement has counts `[1,N,N]`, no entry arguments, no dense RAM and N public input/output pairs. The source and verifier key are independent of N. Only the counts, public rows, header and packed witness change. A public pair cannot be supplied by an ordinary call: their literal tags differ. The native relation must establish the permutation connecting the public input and expected output.

The complete proof includes endpoint transport, commitment, common RCS checks and PCS opening. It therefore measures more than the native permutation reduction.

## Block geometry

The paired cache stores two half-permutations for each complete call. A block holds 256 complete calls. Product and Skip have one task per block: [cache construction](https://github.com/morgana-gpt/zoltraak/blob/cf4685284fa3ad8be919091e9a5581fc42a7a4f6/src/verifier/prover/chi/cache.rs#L18-L28), [Product task loop](https://github.com/morgana-gpt/zoltraak/blob/cf4685284fa3ad8be919091e9a5581fc42a7a4f6/src/verifier/prover/chi/mod.rs#L179-L192).

| Complete calls | Blocks / Product and Skip tasks | Block occupancy | Live packed words | PCS domain words | Written words |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 17 | 1 | 6.640625% | 2,143 | 65,536 | 3,072 |
| 256 | 1 | 100% | 32,257 | 65,536 | 32,768 |
| 512 | 2 | 100% | 64,513 | 65,536 | 65,536 |
| 6,144 | 24 | 100% | 774,145 | 1,048,576 | 786,432 |
| 8,192 | 32 | 100% | 1,032,193 | 1,048,576 | 1,048,576 |

Only 17 and 6,144 were proved in this measurement. The other counts were prepared and checked for key equality, CPU outputs, packing and exact resource closure.

At 6,144 calls the block loop exposes one task per configured backend worker. This establishes available parallelism, not 24-worker efficiency. Other phases use different task geometry. Process CPU / wall is an all-process proxy that includes synchronization and other phases; it does not count useful workers.

## Measurements

All measurements used the same fixed key, native release backend and ordinary profile. Each row is the median of three sequential proofs in one process using the same verifier. The first proof is included, with no discarded warmup. Tracing was enabled. The three samples and every span are retained in the JSON reports and CSV files under `benchmarks/keccak-baseline/`.

| Calls | Backend workers | Full proof ms | Paired prefix ms | Verify ms | Proof bytes | Peak RSS KiB |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 17 | 24 | 26.036 | 11.869 | 6.331 | 82,465 | 15,500 |
| 6,144 | 24 | 89.405 | 37.656 | 31.718 | 216,401 | 113,004 |
| 6,144 | 1 | 415.553 | 172.079 | 32.309 | 216,401 | 80,436 |

For the identical 6,144-call statement, 24 workers improve complete proving time by 4.65× and paired-prefix time by 4.57× relative to one backend worker. Rayon stays at 48 in both arms. All six proofs at that count have identical bytes.

The 24-worker full-proof samples range from 80.244 to 90.117 ms; three samples do not establish a stable throughput limit. The known-component key also excludes the full EVM catalogue's component-axis geometry. These results should guide overall prover representation work rather than imply that all EVM work scales like this component.

| Inclusive phase, median ms | 17 / 24 workers | 6,144 / 24 workers | 6,144 / 1 worker |
| --- | ---: | ---: | ---: |
| Scatter and linear maps | 0.108 | 0.514 | 0.552 |
| Commitment | 0.696 | 3.505 | 38.498 |
| Paired Keccak rounds 11 through 1 | 11.869 | 37.656 | 172.079 |
| Common quadratic layer | 2.513 | 6.895 | 21.511 |
| └ Packed Keccak base with R1CS | 2.264 | 4.209 | 17.234 |
| Universal contraction | 0.651 | 1.391 | 3.708 |
| Initial tiling | 0.981 | 5.110 | 22.696 |
| PCS opening | 8.399 | 25.976 | 147.992 |

The base span is inside the common layer; do not add it again. Product, Skip and Local totals in `spans.csv` aggregate all 12 occurrences across prefix and base. Their inclusive times also overlap parent phases. Per-phase medians need not sum to the median complete proof.

Local takes about 1.4 ms in all three arms. Median process CPU / wall is 7.63, 13.24 and 1.00 respectively. These are observations of this small fixed key, not an attribution of the full EVM Local callback.

## Parameters and provenance

The measured native rlib was built at `fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd` with Rust 1.98.1, release opt3, `-C target-cpu=native`, prover/bitz/default features and the system allocator. The host is an AMD EPYC 7443P with 24 physical cores and 48 hardware threads. Its selected CPU features include AVX2, PCLMUL and VPCLMUL; GFNI and AVX512 are absent. Product therefore uses the existing bucket path. The full manifest and native rlib hash are preserved in `native-build-manifest.json`.

Fixed profile: `x_max=24`, `y_max=24`, `z_max=16`, `chunk_bits=8`, Boolean backend `Ordinary`, log inverse rate 1. The compiled key has input bits 13, output bits 6, component bits 2 and tuple width 52 (rounded to 64). The PCS stack is `max(header.word_bits,16)`. The key SHA256 is `b55c85819a5734620ad53836c1974314561e764caa67333c9e9b1697dc6cf82d`.

The donor's pinned standalone benchmark uses a different GKR transcript and committed/public-output boundary, plus Jemalloc: [hash_batch.rs](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/keccak_gkr/benches/hash_batch.rs#L1-L40). Its protocol is useful context, but this RCS benchmark is not a direct timing comparison to it.

Proof timing begins after fixture loading, source/key preparation, packing and the input-buffer clone. It includes `prove_owned` through complete proof creation. Verification and file writing are separate. Key preparation is about 0.7 ms in these small-key runs and is recorded separately. The trace subscriber's overhead remains included.

## Output and proof audit

Fixtures use a zero first input and deterministic SplitMix64 for subsequent input lanes, seed `0x6b656363616b0001`. The scalar Rust reference checks the zero-state known answer and agrees with the pinned donor CPU permutation on every prepared pair.

After the parent's nine actual proofs, a separate Python implementation recomputed all 6,144 outputs using a triangular-number Rho/Pi cycle rather than the Rust rotation table. Every output matched. The auditor checked each proof's length, SHA256, recorded Keccak digest and final written-lane byte. Fresh independent verification accepted each distinct proof and rejected a separate public claim with one expected output bit changed. No new proof was generated by this audit.

All three measured keys and public claims match their original prepared artifacts. In the raw proof reports, `independent_scalar_and_donor_outputs_agree: false` means the `prove` command loaded an existing claim instead of invoking fixture generation; it does not report a failed comparison. The separate preparation and audit reports record the actual positive checks.

The 6,144-call proof SHA256 is `8ee96eb7e97f920e5555309c03ae5f3795f1a9439cd981478925d4d432b974b6` for both worker settings. Large claim files, verifier keys, generated binaries and proof bytes remain on HDD at `/home/codex/work/evm-message-proof-artifacts/keccak-baseline/`; they are not added to Git.

## Reproduction

`benchmarks/keccak-baseline/build.sh` links the retained native dependency directory and verifies the measured rlib hash. Its default output is the ignored `.local/keccak-baseline/keccak-baseline`. Override `NATIVE_DEPS` only to relocate the same dependency build; a different rlib is rejected. The benchmark source and copied trace subscriber are unchanged from the measured executable.

```sh
bash benchmarks/keccak-baseline/build.sh
KECCAK_BASELINE_BIN="$PWD/.local/keccak-baseline/keccak-baseline"
KECCAK_BASELINE_DATA="$PWD/.local/keccak-baseline/data"
RAYON_NUM_THREADS=48 KECCAK_BACKEND_THREADS=24 \
  "$KECCAK_BASELINE_BIN" prepare 6144 "$KECCAK_BASELINE_DATA/prepared"
RAYON_NUM_THREADS=48 KECCAK_BACKEND_THREADS=24 KECCAK_BASELINE_TRACE=1 \
  "$KECCAK_BASELINE_BIN" prove "$KECCAK_BASELINE_DATA/prepared/claim.json" \
  "$KECCAK_BASELINE_DATA/measured-24" 3
RAYON_NUM_THREADS=48 KECCAK_BACKEND_THREADS=1 KECCAK_BASELINE_TRACE=1 \
  "$KECCAK_BASELINE_BIN" prove "$KECCAK_BASELINE_DATA/prepared/claim.json" \
  "$KECCAK_BASELINE_DATA/measured-1" 3
```

The `verify CLAIM.json PROOF_DIRECTORY` command takes an independent public claim. No serialized statement or private frame is accepted as its public input. Each prove invocation also verifies its proof and rejects a changed expected-output claim. Coordinate any future timing run; no further Keccak kernel optimization is implied by this baseline.
