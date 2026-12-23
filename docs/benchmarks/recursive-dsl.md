# Fixed and self-recursive XMSS roots on the affine DSL

## Verifying key identity

After switching Fiat–Shamir to the V-SPARK key, one new leaf plus its
root took **876.2 ms** with the fixed root and **1,029.5 ms** with
self-recursion. Both runs verified the same 20,800 signatures. These
are medians of five pairs on 24 physical cores using the settings below.

| Topology | Paired ms before | Paired ms after | Peak GiB before | Peak GiB after |
|---|---:|---:|---:|---:|
| Fixed | 887.8 | 876.2 | 4.61 | 3.77 |
| Self | 1,034.1 | 1,029.5 | 5.72 | 3.78 |

The main saving was in key construction. Hashing the graph avoids a
large temporary JSON serialization of the sparse tensor. With two
signatures per child and 24 workers, median fixed-root setup fell from
7.54 s to 3.94 s across three process starts per version. The new IDs
change transcript challenges, so proof lengths and recursive witness
counts can differ even on the same inputs.

## Matched results before the identity change

The earlier seven-trial run on 24 physical cores measured a 155.0 ms
difference. The extra time in the fold prover accounts for about half.

All times are median wall milliseconds. The paired column is the median of
each trial's leaf plus root. Verification is the final receiver's check of
the root, including both carried openings. Peak RSS covers the whole process,
including setup and staging.

| Cores | Topology | Leaf | Root | Paired | Verify | Peak GiB |
|---:|---|---:|---:|---:|---:|---:|
| 24 | Fixed | 392.4 | 491.2 | 882.8 | 42.2 | 4.78 |
| 24 | Self | 398.3 | 638.6 | 1,037.8 | 54.3 | 5.75 |
| 10 | Fixed | 728.9 | 777.9 | 1,506.3 | 42.2 | 4.46 |
| 10 | Self | 723.5 | 1,012.2 | 1,735.4 | 54.6 | 5.39 |

Both programs verified the same 16 batches of 1,300 XMSS signatures.
A fixed root accepts sixteen standalone XMSS proofs and folds openings of
the smaller XMSS key. A self-recursive node can mix signatures and child
proofs. It folds openings of the full recursive key, including the verifier
itself. The three-level test checks that a mixed node produces identical
proof bytes from generated images and from the sparse tensor.
See [src/programs/xmss_root/prove.rs:59-82](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/programs/xmss_root/prove.rs#L59-L82),
[src/programs/aggregate/mod.rs:97-165](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/programs/aggregate/mod.rs#L97-L165)
and [examples/recursion/tests/roundtrip.rs:16-49](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/examples/recursion/tests/roundtrip.rs#L16-L49).

## How much of the gap is the fold?

| Cores | Fixed fold | Self fold | Extra fold | Extra paired | Share |
|---:|---:|---:|---:|---:|---:|
| 24 | 5.9 | 84.5 | 78.6 | 155.0 | 51% |
| 10 | 6.4 | 116.6 | 110.2 | 229.1 | 48% |

These are separate medians of nine replays on the verified children. Each
replay checks its result against the original root. The timer covers the
host fold prover alone. Reducing children, checking the fold, constructing
its circuit witness and proving the outer circuit are outside this timer.
The percentages estimate a contribution from separate runs.
See [examples/common/fold.rs:5-31](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/examples/common/fold.rs#L5-L31).

Before parallelizing the fold on 24 cores, self-recursion took 1,793.5 ms
per pair. Root witness preparation took 873.3 ms, of which the isolated
fold cost 828.8 ms. Witness preparation now takes 129.8 ms. Independent
forward products run across claims in transcript order. At the common
row challenge there is still one transpose per matrix. The remaining
weight contractions can share that result and run in parallel.
See [src/verifier/prover/fold.rs:26-86](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/verifier/prover/fold.rs#L26-L86)
and [src/verifier/prover/fold/axis.rs:179-227](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/verifier/prover/fold/axis.rs#L179-L227).

## Where the rest of the time goes

In separate runs, temporary local timers measured these root stages in
milliseconds. Witness preparation includes the next three rows. Image
generation, cleanup and smaller steps are included in the whole root.
Stage medians do not add exactly to the median total.

| Stage | 24 fixed | 24 self | 10 fixed | 10 self |
|---|---:|---:|---:|---:|
| Witness preparation including fold | 45.2 | 128.7 | 74.8 | 194.0 |
| Child reductions | 20.1 | 19.6 | 38.9 | 37.8 |
| Fold prover in the root | 5.6 | 81.6 | 5.9 | 118.1 |
| Fold check and witness frames | 5.9 | 7.8 | 5.9 | 7.8 |
| Packing and statement | 21.7 | 24.0 | 30.1 | 32.8 |
| Scatter and linear maps | 18.9 | 21.8 | 19.7 | 21.5 |
| Commitment and out-of-domain evaluation | 39.8 | 51.9 | 74.3 | 100.6 |
| Keccak rounds 11–1 | 107.6 | 112.1 | 216.7 | 229.2 |
| Common quadratic layer | 101.1 | 115.8 | 123.6 | 145.0 |
| Linear contraction | 29.6 | 33.4 | 41.5 | 46.4 |
| Tiling | 32.4 | 35.3 | 51.1 | 54.7 |
| WHIR opening | 56.3 | 78.7 | 97.8 | 144.5 |
| Whole root | 492.7 | 636.1 | 783.7 | 1,020.4 |

On 24 cores, commitment plus opening added about 35 ms, followed by
15 ms in the common layer. The linear contraction difference was about
4 ms. On 10 cores, commitment plus opening added about 73 ms. These
measurements compare complete programs, so they do not isolate the
effect of changing the commitment domain alone. The temporary timers
are absent from the published benchmark. The measured stages correspond
to [src/programs/xmss_root/prove.rs:59-108](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/programs/xmss_root/prove.rs#L59-L108),
[src/programs/aggregate/prove/scheduled.rs:40-72](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/programs/aggregate/prove/scheduled.rs#L40-L72)
and [src/verifier/prover/mod.rs:82-126](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/verifier/prover/mod.rs#L82-L126).

## Root size

| Topology | Packed words | Domain | WHIR lanes sent | Keccak calls | Tiles | Leaf bytes | Root bytes |
|---|---:|---:|---:|---:|---:|---:|---:|
| Fixed | 15,678,852 | 2²⁴ | 60 | 93,016 | 671 | 212,249 | 307,313 |
| Self | 17,065,296 | 2²⁵ | 33 | 98,136 | 730 | 214,665 | 271,073 |

Byte counts cover the proof transcript only. Public statements, headers
and the fixed root's public opening pair are separate. Each root lane
spans 1/64 of its domain. The wider domain needs fewer transmitted lanes
per query, which helps explain the smaller self-recursive proof.
See [src/verifier/prover/mod.rs:123-133](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/verifier/prover/mod.rs#L123-L133).

The self-recursive root is 288,080 words above 2²⁴. Summing frame widths
times counts for ordinary components and retaining the compact Keccak
inputs gives 17,048,409 words before tile padding. Removing all 16,887
padding words would leave 271,193 words to save elsewhere.
See [src/verifier/prover/pack.rs:133-151](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/src/verifier/prover/pack.rs#L133-L151)
and [examples/recursion/src/main.rs:10-37](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/examples/recursion/src/main.rs#L10-L37).

## Reproduction

AMD EPYC 7443P, one worker per physical core. Each group used the same
ordering by public key then message. The signer export was 33,696,000
bytes, SHA-256 `e84c44e75442de85d177d97bc9b7f7f6fd64c8d8809f604df0b46c1c51947dd4`.
Set `SIGNERS` to this file. Both runs used child rate 1/4 and root rate 1/2.
The first leaf was freshly proved alongside fifteen staged siblings. Each
trial included witness generation, packing and proving. Setup and proof
verification were outside the timer. Each program verified all proofs.
After one warmup, the 24-core runs used seven trials and the 10-core runs
used five. See [examples/xmss/examples/root.rs:46-129](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/examples/xmss/examples/root.rs#L46-L129)
and [examples/recursion/src/main.rs:113-179](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/examples/recursion/src/main.rs#L113-L179).

```sh
export RUSTUP_TOOLCHAIN=nightly-2026-12-09
export RUSTFLAGS="-C target-cpu=native"
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo xtask codegen recursion
cargo xtask codegen xmss
cargo build --locked --release --manifest-path examples/recursion/Cargo.toml
cargo build --locked --release --manifest-path examples/xmss/Cargo.toml --features xmss-root --example root

for workers in 24 10; do
    trials=7
    if [ "$workers" = 10 ]; then trials=5; fi
    cores="0-$((workers - 1))"
    taskset -c "$cores" examples/xmss/target/release/examples/root 1300 "$workers" "$SIGNERS" "$trials" 2
    taskset -c "$cores" examples/recursion/target/release/recursion "$workers" 1300 16 "$trials" 0 0 "$SIGNERS"
done
```

To measure the isolated fold and print [component reports](recursion-components.md),
rerun each binary with `RECURSION_STATS=1` and one measured trial.
Each runner reports static sizes once per key and call counts for the
verified warmup leaf and root. The fold replay runs outside the timer.
