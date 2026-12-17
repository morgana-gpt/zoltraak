# Fixed-key workload scaling measurement

This benchmark repeats one validated admitted-message PermCS witness 1, 2, 3,
and 4 times under the same compiled program and verifier key. It measures
proving overhead and component batching for this fixed workload. It is not a
block, a batch of independently allocated EVM transactions, or one EVM message
with repeated calls: the original run identifiers and allocator origins repeat.

The source and backend are frozen at commit
`1ac228eb49650e33519ccf92cb1e97360b1fcf5e`, before subsequent program changes.
This baseline includes both the inactive-contraction and cold sparse-support
fixes. The frozen Lean export has 855 source definitions; its Rust library has
897 components. The typed `MessageProofBridge` adds 12 boundary schemas and one
entry anchor, giving 910 components. The executable asserts the baseline
program identity before proving.

## Construction and validation

First, the ordinary message validator checks the original frames against the
independent typed claim. Each of N copies repeats every source component frame
and every typed boundary adapter frame. Copy k adds k times the original public
row count to each adapter's public address. The public read-once table is the
concatenation of N copies of the independently derived typed rows. Exactly one
entry-anchor frame remains, because the backend supplies exactly one root call.

Thus every source boundary closes within its own copy, and the adapter rows use
distinct public addresses. Source counts and schema counts multiply by N;
the anchor count remains one. Neither the program nor the key depends on N.
The original 1 through 4-copy run evaluates every actual local constraint,
checks counts against frames, and checks integer equality of the complete tuple
multisets including backend root/read-once boundaries. The larger-size
validation method is stated below. Changing a public row fails this balance at
every N. Reusing the original public addresses fails at N greater than one;
the N = 1 negative-address check is inapplicable.

| Copies | Source visits | Adapter visits including anchor | Keccak calls | Public rows | Frame words | Explicit port words, both sides |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 445 | 36 | 17 | 35 | 15,345 | 34,138 |
| 2 | 890 | 71 | 34 | 70 | 30,689 | 68,274 |
| 3 | 1,335 | 106 | 51 | 105 | 46,033 | 102,410 |
| 4 | 1,780 | 141 | 68 | 140 | 61,377 | 136,546 |

The source Boolean rows are 293,541 times N and Boolean terms are 1,813,697
times N. The adapter has no Boolean constraints. Frame words exclude the
backend's Keccak midpoints; actual packed words, dyadic tiles, header domains,
PCS domains, and written lanes/words are reported separately by the prover.

## Running the measurement

The maintained harness is [evm_workload_scaling.rs](../examples/evm_workload_scaling.rs).
Build the tool against the frozen baseline source:

```sh
cargo build --release --manifest-path tools/evm-message-proof/Cargo.toml --bin evm-workload-scaling
tools/evm-message-proof/target/release/evm-workload-scaling SOURCE WITNESS INDEPENDENT_CLAIM OUTPUT_DIR validate
tools/evm-message-proof/target/release/evm-workload-scaling SOURCE WITNESS INDEPENDENT_CLAIM OUTPUT_DIR prove
```

The `validate` mode performs the four local/multiset checks without constructing
a verifier or proving. The `prove` mode repeats those checks, constructs one
verifier, and packs all four workloads before any proving timer begins. It
records one cold N = 1 warm-up, then three serial rounds in orders
1/2/3/4, 2/3/4/1, and 3/4/1/2. Exclude the warm-up from scaling medians; report
its time separately. Packed-buffer clones occur outside the proving timer.
Every generated proof must verify, and the same proof must reject a changed
public statement. All proofs are retained.

The output includes compile/setup/packing times separately from proving and
verification, phase timings, peak process RSS, proof bytes, public counts,
packed words, tiles, header domain, PCS domain, and actual written lanes/words.
The same minimum PCS domain can contain multiple workload sizes; do not infer
the PCS size from the header domain. Keep the generic x86_64 release build,
ordinary Boolean profile, protocol 14, inverse-rate log 1, and existing thread
configuration fixed. The baseline runs used 24 backend and 48 Rayon threads.
Serialize measurements and avoid concurrent source exports/builds/proofs.

The exact machine-local invocation, input hashes, linked release-library hash,
executable hash, and initial validation are recorded in
[data/workload-scaling-inputs.json](data/workload-scaling-inputs.json). The
initial executable was linked directly against the unchanged maintained release
library from the baseline to avoid rebuilding it during the timing window.
The timing report and summary are recorded below. The harness was linked with
`rustc -O` against the exact existing Cargo release library. Compare workload
sizes within this executable; its absolute time need not match a different
CLI executable.

## Actual proof measurements

All 13 proofs verified, including the cold warm-up, and all 13 changed public
statements rejected. The table gives medians of the three rotated warm samples.
Source compilation took 5.077 s; key setup took 19.372 s; the separate cold
N = 1 warm-up took 5.745 s. None of those setup/warm-up times is included in the
warm medians.

| Copies | Median prove time | Packed words | Tiles | Header log | Written lanes | Written words | Proof bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 5.060 s | 15,770 | 409 | 14 | 16 | 16,384 | 114,529 |
| 2 | 5.330 s | 31,539 | 409 | 15 | 31 | 31,744 | 141,353 |
| 3 | 5.614 s | 47,308 | 773 | 16 | 47 | 48,128 | 174,465 |
| 4 | 5.782 s | 63,077 | 409 | 16 | 62 | 63,488 | 195,569 |

Every workload uses the same 65,536-word PCS domain (log 16), with 1,024 words
per written lane. The N = 3 count needs more dyadic tiles than the adjacent
powers of two. Peak process RSS was 2,510,636 KiB; this is a single-process
high-water mark that includes setup, not separate per-workload memory usage.

The four-times workload takes 1.143 times the one-times proving time. A
least-squares fit to these four medians is T(N) = 4.834 s + 0.245 s times N.
This is a description of this small, fixed-domain experiment; it is not an
asymptotic cost model or a transaction-throughput claim. It gives direct
evidence of substantial fixed overhead within the current PCS floor.

The universal-contraction span has median 1.372 s at both endpoints; the paired
Keccak-round span has median 1.359 s at both endpoints. These spans can nest
inside other spans: do not add all tracing times. One cached source/manifest
hashing command took 0.293 s during the first measured round. No other
build/export/proof overlapped; the table retains all three samples per size
without correcting or discarding them.

The [complete report](data/workload-scaling-report.json) contains all raw
samples and phase timings. The [summary](data/workload-scaling-summary.json)
contains the fit, geometry, disclosure, and hashes of all 13 proof artifacts.
The proof files and independently derived statements/headers remain in the
machine-local output directory listed in the input manifest.

## Native CPU comparison

The generic build above omitted the host's hardware carryless-multiply/vector
paths. Rebuilding the same frozen source and all dependencies with
`RUSTFLAGS='-C target-cpu=native'` gives the following medians. The host compiler
cfg includes AVX2, PCLMULQDQ, VPCLMULQDQ and SSSE3; it excludes GFNI and AVX-512.
The backend still has 24 configured workers. All 13 native proofs verify, all
changed statements reject, and every proof is byte-identical to the matching
generic proof. Program identity, statements, headers, parameters and security
tables are unchanged.

| Copies | Generic prove median | Native prove median | Native paired Keccak span | Native contraction span |
| --- | ---: | ---: | ---: | ---: |
| 1 | 5.060 s | 0.340 s | 10.733 ms | 189.908 ms |
| 2 | 5.330 s | 0.352 s | 10.662 ms | 189.735 ms |
| 3 | 5.614 s | 0.360 s | 10.644 ms | 193.282 ms |
| 4 | 5.782 s | 0.366 s | 10.718 ms | 190.323 ms |

Native source compilation took 4.919 s, key setup 18.997 s, and the separate
cold N = 1 warm-up 1.030 s. These are excluded from the warm medians. This is a
host-specific build comparison under the same small fixed-key workload, not an
asymptotic throughput estimate. The native run's peak reported RSS was
2,524,016 KiB.

Three distinct sources of flat cost should be distinguished:

* The PCS floor is an admitted protocol range: pinned LeanVM sets
  [MIN_STACKED_LOG = 16](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/verifier/src/layout.rs#L92-L94),
  and the [WHIR tables and configuration checks](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/verifier/src/whir.rs#L43-L67)
  admit log sizes 16 through 30.
* The paired Keccak cache separately uses
  [one block per 256 calls, interleaving both halves](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/src/verifier/prover/chi/cache.rs#L18-L45).
  Product and Skip dispatch one task per block, so these particular passes expose
  only one block task at 17 through 68 calls. Configured workers do not imply
  occupancy. The [physical first pass](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/src/verifier/prover/chi/mod.rs#L631-L640)
  still reads 32 packs. Its [hardware-path selection](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/src/verifier/prover/chi/mod.rs#L39-L112)
  is compile-time, not runtime CPU detection. Generic Skip/Tables/Product span
  medians were 867/275/147 ms; native medians were 2.98/1.04/3.82 ms.
* Inactive source folding is skipped, but matrix values are still reconstructed
  [at fresh off-cube points from the authoritative graph](https://github.com/morgana-gpt/zoltraak/blob/fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd/src/verifier/matrices.rs#L326-L365).
  This work depends primarily on the fixed key and selected component set,
  which are unchanged across these sizes. Dropping inactive matrix values would
  change the required off-cube product and is not a valid shortcut.

The [native build manifest](data/workload-scaling-native-build.json) records
actual flags, compiler version, cfg, executable/library hashes, and profile.
The [native raw report](data/workload-scaling-native-report.json) retains all
samples. The [native summary](data/workload-scaling-native-summary.json)
contains all 13 verified generic/native proof-hash comparisons. Larger
workloads that cross the PCS and native-block floors remain a separate
measurement; no such result is inferred here.

## Extending the workload sizes

The optional arguments after the mode are a comma-separated list of distinct
multipliers (1 through 512) and a measured-round count (1 through 100, default
3). Defaults preserve the original 1/2/3/4 schedule. An N = 1 cold warm-up is
always added; the measured sizes rotate one position each round.

```sh
# Run only when the serial proof slot is free.
evm-workload-scaling SOURCE WITNESS INDEPENDENT_CLAIM OUTPUT_DIR prove 8,16,32,64 3
# Prepare/check all larger boundaries without constructing a key or proving.
evm-workload-scaling SOURCE WITNESS INDEPENDENT_CLAIM OUTPUT_DIR validate 8,16,32,64,256,512 3
```

The original message's actual local equations are validated first. Each large
source frame is then checked byte-for-byte against its original, in copy order;
only boundary-schema address words change, and those adapters are explicitly
checked to have no local equations. This establishes local validity without
re-evaluating hundreds of millions of identical equations. For 1 through 4
copies the harness also retains the direct all-frame local-equation check.
Every size still receives a full streaming integer multiset check over all
actual source/adapter tuples and public boundaries, plus changed-row and
duplicate-address negative checks. Every measured proof must actually verify.

Frame tables are generated and packed one size at a time, then dropped. Only
compact packed buffers are retained between measured rounds. Streaming tuple
accumulation avoids materializing every tuple of a large repeated workload.
At 512 copies one frame table is 7,856,129 words, approximately 60 MiB; the
negative-address audit may temporarily hold one additional copy. Fixed-key
setup and prover allocations remain separate costs.

| Copies | Keccak calls | Paired-cache blocks | Source visits | Public rows |
| --- | ---: | ---: | ---: | ---: |
| 8 | 136 | 1 | 3,560 | 280 |
| 16 | 272 | 2 | 7,120 | 560 |
| 32 | 544 | 3 | 14,240 | 1,120 |
| 64 | 1,088 | 5 | 28,480 | 2,240 |
| 256 | 4,352 | 17 | 113,920 | 8,960 |
| 512 | 8,704 | 34 | 227,840 | 17,920 |

Validation-only checks passed at every listed size. Actual native proof
measurements for these sizes are recorded below. The [extension validation/build record](data/workload-scaling-extension.json)
records the method, artifact hashes and measured boundary counts. These are
closed PermCS repetitions under the original key; repeated run/allocator
origins still preclude interpreting them as an EVM transaction batch.

## Native measurements beyond the floors

The same native executable and fixed program/key were measured at 8/16/32/64
copies, then separately at 256/512 copies. Each process used an N = 1 cold
warm-up followed by three rotated rounds. All 20 further proofs verified and
all changed statements rejected. Proof bytes agree across all three rounds at
each multiplier; both warm-up proofs agree with the original N = 1 proof.

| Copies | Median prove time | Measured range | PCS log | Keccak cache blocks |
| --- | ---: | ---: | ---: | ---: |
| 1 | 0.340 s | 0.337–0.343 s | 16 | 1 |
| 2 | 0.352 s | 0.350–0.353 s | 16 | 1 |
| 3 | 0.360 s | 0.356–0.361 s | 16 | 1 |
| 4 | 0.366 s | 0.364–0.368 s | 16 | 1 |
| 8 | 0.422 s | 0.410–0.465 s | 17 | 1 |
| 16 | 0.490 s | 0.482–0.490 s | 18 | 2 |
| 32 | 0.653 s | 0.651–0.656 s | 19 | 3 |
| 64 | 0.983 s | 0.971–0.989 s | 20 | 5 |
| 256 | 3.119 s | 3.106–3.173 s | 22 | 17 |
| 512 | 6.023 s | 4.346–6.041 s | 23 | 34 |

The larger sizes cross both the minimum PCS domain and the single-block
Keccak range. The matrix-contraction span remains approximately 190 ms; the
paired Keccak span is approximately 28 ms at 256 copies and 41 ms at 512.
That flat matrix cost becomes a smaller fraction of total proving time.
At 512 copies the common quadratic span varies from approximately 3.923 s to
5.6 s and accounts for most of the observed proving-time spread. All three
samples are retained; its cause has not been established by these measurements.
Peak reported RSS in the large run was 9,884,012 KiB, approximately 9.43 GiB.

See the complete [8–64 raw report](data/workload-scaling-native-extended-report.json)
and [256/512 raw report](data/workload-scaling-native-large-report.json).
Their [8–64 summary](data/workload-scaling-native-extended-summary.json) and
[256/512 summary](data/workload-scaling-native-large-summary.json) retain every
sample, phase range, geometry, and proof hash. The benchmark remains a closed
PermCS repetition measurement; no block/transaction throughput claim is made.
