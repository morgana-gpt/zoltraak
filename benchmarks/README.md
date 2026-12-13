# ZoltraaK benchmarks

[Results and source files](#where-to-look) · [XMSS layout](#xmss-witness-sharing) · [Keccak](#keccak-and-hashcaster-2) · [R1CS](#boolean-r1cs-and-the-xmss-hybrid) · [Run the benchmarks](#reproduce-the-measurements)
[the domain results](xmss-layout/domain-medians.csv), filter on `n = 1400`, and compare `sum` and `wire_proxy`. The [layout code](xmss-layout/src/main.rs#L73-L158) reuses witness data between Sponge and Keccak. The experiment runs inside the benchmark. The default XMSS prover still uses its original layout.

## Where to look

Each row below points to one of the seven result files. Compare rows within a file at the same `n` and `threads`. The timing columns cover different amounts of work.

| Question | Results | Implementation | Compare |
|:--|:--|:--|:--|
| How much does sharing witness columns save? | [Layout medians](xmss-layout/medians.csv) | [Alignment and sharing](xmss-layout/src/main.rs#L24-L158) | `base`, `order`, `share` by `sum` |
| Which layout is fastest or smallest? | [Domain medians](xmss-layout/domain-medians.csv) | [Domain selection](xmss-layout/src/main.rs#L173-L228) | `base`, `wide`, `share` by `sum`, `wire_proxy` |
| How fast is a complete Keccak proof? | [Keccak medians](keccak-comparison/medians.csv) | [Tiled](keccak-comparison/src/bin/tiled.rs) · [Flock](keccak-comparison/src/bin/flock.rs) | `prove`, `us_per_perm`, `wall`, `proof` |
| How fast is the original Hashcaster 2 reduction? | [Hashcaster 2 medians](keccak-comparison/hashcaster2/medians.csv) | [Upstream wrapper](keccak-comparison/hashcaster2/src/main.rs) | `check`, `check_us` |
| How fast are independent Boolean constraints? | [Mixer](r1cs-comparison/mixer.csv) | [Tiled mixer](r1cs-comparison/src/bin/boolean.rs) · [Flock mixer](r1cs-comparison/src/bin/flock_boolean.rs) | `prove`, `witness`, `wall` |
| What changes with calls and memory? | [RAM](r1cs-comparison/ram.csv) | [Stateful program](r1cs-comparison/src/bin/ram.rs) | `from_frames`, `end_to_end` |
| Does splitting XMSS into two proofs help? | [XMSS application](r1cs-comparison/application.csv) | [Arithmetic and Keccak split](r1cs-comparison/src/bin/hybrid.rs) | `mode`, `end_to_end`, `verify`, `extra_public` |

The recorded runs used an Apple M4 Max with 36 GiB of memory, macOS 26.5.2 and Rust 1.98.1 in release mode. Each result is the median of seven runs after one warm-up. Keccak and R1CS used 1 and 10 threads. The layout experiments used 10. Times are in milliseconds unless a column specifies microseconds or throughput. Sizes are in bytes unless marked otherwise. Each column has its own median, so adding displayed phases can give a different total.

## XMSS witness sharing

Each signature makes 170 short and 16 full Sponge calls. Sponge and Keccak both need the 25 output words of each permutation. With matching row blocks, two tile descriptors can point to the same physical words in the committed table.

1. [`align`](xmss-layout/src/main.rs#L32-L63) reorders Keccak rows to match Sponge blocks of the same length. Unmatched blocks keep their original storage.
2. [`shrink`](xmss-layout/src/main.rs#L73-L158) checks equality before sharing columns and checks zeros before omitting them. A matched short call saves 25 output words, 7 input words and 14 fixed zeros. A matched full call saves 25 output words and 8 input words.
3. [The measurement loop](xmss-layout/src/main.rs#L159-L228) keeps every call, the round-12 midpoint and the original verifier. It rotates the layout order on the same signature fixtures and verifies every proof.

### Reading the 1,400-signature result

The [domain sweep](xmss-layout/domain-medians.csv) isolates the effect of shrinking the domain after sharing. `sum` measures solving, packing and proving. `wire_proxy` sums the serialized proof and header, excluding the unchanged public statement.

| Mode | Physical layout | Live 64-bit words | Domain | `sum` (ms) | `wire_proxy` (bytes) |
|:--|:--|--:|--:|--:|--:|
| `base` | Original | 36,076,605 | 2²⁶ | 720.03 | 290,712 |
| `wide` | Shared, original domain | 24,458,653 | 2²⁶ | 665.02 | **279,148** |
| `share` | Shared, smallest fitting domain | 24,458,653 | 2²⁵ | **617.36** | 308,448 |

Sharing saves **32.2% of live words**. The table now fits below 2²⁵ words. With the smaller domain, `commit` falls from 112.33 to 67.44 ms and `pcs_open` from 120.29 to 70.86 ms. Repacking costs about 11 ms more. Overall, `share` saves **14.3% of time** and adds 6.1% to the combined size. Keeping the original domain with `wide` saves **7.6% of time and 4.0% of bytes**.

The [other sweep](xmss-layout/medians.csv) replaces `wide` with `order`, which only reorders rows. It measured 12.6% time savings at 1,400 signatures and 2.1% at 1,300, where both layouts fit the same domain. These are standalone proofs. The [root README](../README.md) measures recursive aggregation on different hardware. The prototype holds both buffers while repacking, so the live-word savings do not establish a peak RAM reduction.

## Keccak and Hashcaster 2

Both sweeps use [the same seeded input generator](keccak-comparison/src/lib.rs) for 4,096 and 65,536 Keccak-f[1600] permutations. They verify proofs or GKR transcripts and compare ordered input and output digests. The rows below come from separate runs at 65,536 permutations and 10 threads.

| Sweep and metric | ZoltraaK tiled | Upstream Hashcaster 2 | Flock AG | Flock RS |
|:--|--:|--:|--:|--:|
| Complete proof, `prove` (ms) | **172.60** | — | 250.43 | 280.47 |
| Keccak phase in that run, `check` (ms) | 118.08 | — | **94.91** | 128.65 |
| Separate upstream comparison, `check` (ms) | — | 182.11 | **81.45** | 116.44 |

**Complete proofs.** Tiled uses paired 12-round halves and commits 4,864 bits per permutation including padding. Flock commits 43,008. Flock AG spends less time checking Keccak, but commitment and opening together take about 158 ms versus 51 ms for tiled. The polynomial commitment scheme (PCS) opening accounts for 386,700 of Flock AG's 397,041 proof bytes and 200,532 of tiled's 233,592 bytes.

**Upstream comparison.** The wrapper calls [the original Hashcaster 2 example](https://github.com/levs57/hashcaster2/blob/f52c8ef51f7245d82203695557d843d87144090f/examples/main_protocol.rs). Its 24-round GKR reduction returns a claim about the input. The harness checks that claim against the full input separately. Upstream has no integrated PCS. Compare its `check` with Flock's zerocheck, lincheck and remaining folds only. The two phases end with different claims. A transcript size cannot stand in for a complete proof size.

**Parameters.** Both full systems target 125 bits with rates 1/2, 1/16 and 1/128, adding 1/1024 at 65,536. WHIR and Flock Fast Ligerito use different fields, Merkle hashes, query counts and grinding settings. Equal effective security was not established. See the [configuration generator](keccak-comparison/src/bin/config.rs) and the [m28](keccak-comparison/configs/m28_fast.toml) and [m32](keccak-comparison/configs/m32_fast.toml) schedules. The pinned Flock engine had removed Keccak, so [the extractor](keccak-comparison/extract_encoder.py) takes Flock's own circuit from revision `c2d0c248`.

## Boolean R1CS and the XMSS hybrid

| Workload at 10 threads | Rmfe16 (ms) | Rs64 (ms) | Flock AG (ms) | Timer |
|:--|--:|--:|--:|:--|
| 65,536 independent mixers, 2,048 ANDs each | 76.85 | 41.45 | **27.34** | `prove` |
| 65,536 updates to 1,024 RAM cells | 75.09 | **48.70** | 102.97 | `from_frames` |
| Arithmetic only, 256 signatures | 41.23 | **39.94** | 143.18 | `main` in `cut-*` |

Flock's mixer advantage depends on the workload. The RAM test includes calls, public inputs and adapter work. The [application modes](r1cs-comparison/src/bin/hybrid.rs#L224-L335) use [the same signature fixtures](r1cs-comparison/src/fixture.rs).

- `baseline` proves XMSS with R1CS and Keccak together. At 256 signatures and 10 threads it takes **134.52 ms** end to end.
- `cut-*` removes Keccak and its call links to measure the remaining arithmetic. These proofs cannot establish signature validity.
- `public-*` runs two proofs sequentially. The suffix selects the arithmetic backend. The second proof always uses tiled Keccak. `public-flock` takes **562.19 ms** and exposes 19,046,400 additional bytes of intermediate states. A private hybrid with one shared commitment remains unmeasured.

**Rs64 reproducibility.** The recorded Rs64 rows have `rs64_product_degree = 191`. Repository commit `687d6c6` has `PRODUCT_DEGREE = 126` in [the verifier](../src/verifier/rs64.rs). The [build script](r1cs-comparison/build.sh) records the local value. Check that column before comparing reruns.

## Timing and file conventions

- [Shared phase parser](common/timings.py) and [Keccak parser](keccak-comparison/parse.py) define `prove` without witness preparation. `wall` includes it. Tiled `opening` includes the initial tiling sumcheck. The layout CSVs list `tiling` and `pcs_open` separately.
- The [R1CS parser](r1cs-comparison/parse.py) measures `from_frames` from ready witness data, including packing or adapter work. `end_to_end` adds witness generation. `verify` is separate. The [proof size calculation](r1cs-comparison/src/lib.rs) counts `pcs` or `pcs_bytes` inside the proof size.
- [RSS helper](keccak-comparison/rss.py) records peak resident memory for the entire process, including warm-up and verification. Each suite keeps per-run JSON, traces and build logs in its [ignored](.gitignore) `raw/` directory.
- The [shared ladder](common/m28_f4_g3.toml) is a generator cross-check. The [R1CS generator](r1cs-comparison/src/bin/config.rs) writes separate Flock profiles for the mixer ([m24](r1cs-comparison/configs/m24_fast.toml), [m28](r1cs-comparison/configs/m28_fast.toml)), RAM and cut XMSS ([m25](r1cs-comparison/configs/m25_fast.toml), [m29](r1cs-comparison/configs/m29_fast.toml)), and public XMSS ([m26](r1cs-comparison/configs/m26_fast.toml), [m30](r1cs-comparison/configs/m30_fast.toml)). Build before running so Flock embeds the generated profiles.

Each suite is a separate Cargo workspace. The manifest sets the dependencies, features and release flags. The lockfile pins the resolved versions.

| Package | Manifest | Locked dependencies |
|:--|:--|:--|
| XMSS layout | [Cargo.toml](xmss-layout/Cargo.toml) | [Cargo.lock](xmss-layout/Cargo.lock) |
| Keccak | [Cargo.toml](keccak-comparison/Cargo.toml) | [Cargo.lock](keccak-comparison/Cargo.lock) |
| Hashcaster 2 | [Cargo.toml](keccak-comparison/hashcaster2/Cargo.toml) | [Cargo.lock](keccak-comparison/hashcaster2/Cargo.lock) |
| Boolean R1CS | [Cargo.toml](r1cs-comparison/Cargo.toml) | [Cargo.lock](r1cs-comparison/Cargo.lock) |

## Reproduce the measurements

Run the blocks in **zsh from the repository root**. Use a fresh checkout to preserve the recorded CSVs and TOMLs, which the scripts overwrite. The RSS helper requires macOS. Install Git, the Xcode command line tools, Python 3.9+ and the [pinned Rust toolchain](../rust-toolchain.toml). Use the default Cargo target directory and leave Python assertions enabled.

### XMSS layout only

This suite runs without either external benchmark checkout. [`experiment.sh`](xmss-layout/experiment.sh) tests row ordering. [`domain.sh`](xmss-layout/domain.sh) tests domain width. [`analyse.py`](xmss-layout/analyse.py) validates counts, verification and matching statements before computing medians.

```zsh
unset CARGO_TARGET_DIR PYTHONOPTIMIZE
host=$(rustc -vV | awk '/^host:/ {print $2}')
cargo fetch --locked --target "$host" --manifest-path benchmarks/xmss-layout/Cargo.toml
zsh benchmarks/xmss-layout/experiment.sh && python3 benchmarks/xmss-layout/analyse.py
zsh benchmarks/xmss-layout/domain.sh && python3 benchmarks/xmss-layout/analyse.py domain
```

### Prepare Flock for Keccak and R1CS

The build scripts run Cargo offline. Fetch dependencies after both [Keccak preparation](keccak-comparison/prepare.sh) and [R1CS preparation](r1cs-comparison/prepare.sh) have populated the local Rust paths. The following block assumes a new checkout. If a full Flock clone at the pinned revision already exists, set `FLOCK_CHECKOUT` to its absolute path and skip cloning and checkout. Keep this variable exported for both builds.

```zsh
unset CARGO_TARGET_DIR PYTHONOPTIMIZE
host=$(rustc -vV | awk '/^host:/ {print $2}')
export FLOCK_CHECKOUT="$PWD/benchmarks/keccak-comparison/target/flock-source"
git clone https://github.com/succinctlabs/flock.git "$FLOCK_CHECKOUT" &&
  git -C "$FLOCK_CHECKOUT" checkout --detach d5050a6baaccec3270c0609dd74c9f8d75dd5f24
for suite in keccak-comparison r1cs-comparison; do
  zsh "benchmarks/$suite/prepare.sh" &&
    cargo fetch --locked --target "$host" --manifest-path "benchmarks/$suite/Cargo.toml" || break
done
```

### Complete Keccak proofs, then upstream Hashcaster 2

Run the [parent build](keccak-comparison/build.sh), [sweep](keccak-comparison/sweep.sh) and parser first. The [upstream summary](keccak-comparison/hashcaster2/summarize.py) checks the parent inputs, outputs, compiler settings and Flock binary checksum. The [wrapper build](keccak-comparison/hashcaster2/build.sh) requires a clean checkout at the exact revision below. Its [sweep](keccak-comparison/hashcaster2/sweep.sh) reruns Flock.

```zsh
k=benchmarks/keccak-comparison
zsh "$k/build.sh" && zsh "$k/sweep.sh" && python3 "$k/parse.py"

hc="$k/target/hashcaster2"
git clone https://github.com/levs57/hashcaster2.git "$hc" &&
  git -C "$hc" checkout --detach f52c8ef51f7245d82203695557d843d87144090f
cargo fetch --locked --target "$host" --manifest-path "$k/hashcaster2/Cargo.toml"
zsh "$k/hashcaster2/build.sh" && zsh "$k/hashcaster2/sweep.sh" && python3 "$k/hashcaster2/summarize.py"
```

### R1CS and hybrid XMSS

Run the [mixer](r1cs-comparison/mixer.sh), [RAM](r1cs-comparison/ram.sh) and [application](r1cs-comparison/application.sh) sweeps before [`verify.sh`](r1cs-comparison/verify.sh). It parses the complete set, checks proof verification and tampering results, and writes checksums. [`smoke.sh`](r1cs-comparison/smoke.sh) optionally exercises the hybrid modes at 16 signatures without collecting the full timing series.

```zsh
r=benchmarks/r1cs-comparison
zsh "$r/build.sh" &&
  zsh "$r/mixer.sh" &&
  zsh "$r/ram.sh" &&
  zsh "$r/application.sh" &&
  zsh "$r/verify.sh"
```

After a successful run, inspect each comparison's `raw/checks.json`. The layout suite writes `raw/summary.json` and `raw/domain-summary.json`. The published series verified 96 full Keccak proofs, 32 upstream GKR transcripts plus 64 Flock proofs, 544 R1CS and application proofs, and 144 layout proofs, including warm-ups. The R1CS tests also rejected 108 tampered cases.
