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
The harness evaluates every actual local constraint, checks counts against
frames, and checks integer equality of the complete tuple multisets including
backend root/read-once boundaries. Changing a public row fails this balance at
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
