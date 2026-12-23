# One XMSS leaf and a fixed root over sixteen proofs

On 24 cores the fastest fixed configuration took **1,048.4 ms** for one
fresh 1,300-signature leaf and the root covering all 20,800 signatures.
Child WHIR rate **1/4** minimized this sum on both core counts. Rate 1/2
still gives the fastest individual leaf and matches the standalone default.
The root key fixes the child rate. All roots use rate 1/2.

## What changed

The fixed program verifies 16 standalone XMSS proofs using the affine DSL.
It now keeps Boolean selectors one bit wide through both branches of the
equality table. The low branch is XOR and the high branch uses AND.
Arbitrary field coordinates retain the field calculation. The witness
generator also evaluates Boolean products directly.

- The table and its products are in [src/programs/xmss_root/field.rs:353-371](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/xmss_root/field.rs#L353-L371) and [src/programs/xmss_root/field.rs:144-165](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/xmss_root/field.rs#L144-L165).
- The witness operations are in [src/programs/xmss_root/field/witness.rs:207-219](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/xmss_root/field/witness.rs#L207-L219).
- The tests cover every index of 1-, 5-, 6- and 8-bit tables, out-of-range indices and mixed coordinates in [src/programs/xmss_root/field.rs:412-463](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/xmss_root/field.rs#L412-L463).

At rate 1/4 this cut the fixed root's packed witness by 2,970,190 words.
On 24 cores the root took 13.6% less time and the pair took 8.7% less.
The leaf proof size and all component invocation counts stayed the same.
The root now fits under 2²⁴ words by 1,012,950 words. Moving down one
domain level increased the root proof by 31,408 bytes on this input.
The earlier measurements and padded control are in
[docs/benchmarks/xmss-root.md:15-53](https://github.com/morgana-gpt/zoltraak/blob/e62956d740dfaccbcf4e6f61db55cf99ab34d40d/docs/benchmarks/xmss-root.md#L15-L53).

| Fixed, rate 1/4 | Before | After |
|---|---:|---:|
| Root packed words | 18,734,456 | 15,764,266 |
| Root domain in words | 2²⁵ | 2²⁴ |
| Root proof bytes | 277,201 | 308,609 |
| One leaf + root, 10 cores (ms) | 1,821.4 | 1,666.7 |
| One leaf + root, 24 cores (ms) | 1,148.6 | 1,048.4 |
| Root only, 24 cores (ms) | 761.5 | 657.8 |
| Final verification, 24 cores (ms) | 45.7 | 43.1 |

## Which components shrank

Separate diagnostic runs used the same sorted signer file at child rate 1/4
and recorded the witness stride and sum of packed tile lengths per component.
The shape check alone accounts for 74.6% of the total saving. The 3,831
checks correspond to the tiles of the sixteen children. The root itself
has 848 tiles.

| Component | Calls | Words per call before | After | Packed words saved |
|---|---:|---:|---:|---:|
| Child tile shape | 3,831 | 628 | 50 | 2,214,318 |
| WHIR query packet | 592 | 961 | 395 | 335,072 |
| Variable transcript block | 976 | 414 | 154 | 253,760 |
| All others combined | | | | 167,040 |

The three checks build selectors for tile bounds, query depth and remaining
count, and transcript event counts and grinding bits. See
[src/programs/aggregate/shape.rs:91-165](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/aggregate/shape.rs#L91-L165),
[src/programs/aggregate/whir.rs:93-111](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/aggregate/whir.rs#L93-L111) and
[src/programs/aggregate/transcript.rs:103-122](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/aggregate/transcript.rs#L103-L122).

## Median time in milliseconds

| Program | Cores | Child rate | Leaf | Root | Leaf + root | Final verification |
|---|---:|---:|---:|---:|---:|---:|
| Self-recursive | 10 | 1/4 | 728.7 | 874.5 | **1,602.6** | 329.7 |
| Self-recursive | 24 | 1/4 | 398.3 | 600.0 | **999.4** | 330.2 |
| Fixed | 10 | 1/2 | 632.0 | 1,107.4 | **1,740.0** | 43.2 |
| Fixed | 10 | 1/4 | 722.5 | 942.7 | **1,666.7** | 43.2 |
| Fixed | 24 | 1/2 | 349.9 | 736.4 | **1,086.3** | 43.8 |
| Fixed | 24 | 1/4 | 390.5 | 657.8 | **1,048.4** | 43.1 |

The self-recursive control uses the affine DSL for XMSS and public rows
and the legacy word DSL for the recursive verifier. At 1/4 the fixed pair
still took 4.0% longer on 10 cores and 4.9% longer on 24 cores. Its
24-core final verification was 7.7× faster. The control has one naive
matrix key while the fixed program uses separate V-SPARK keys for the
leaf and root. This comparison measures the whole programs and cannot
attribute the gap to the DSL alone.

- The two fixed keys are built in [examples/xmss/src/lib.rs:11-17](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/examples/xmss/src/lib.rs#L11-L17) and [src/programs/xmss_root/mod.rs:158-178](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/xmss_root/mod.rs#L158-L178).
- The control key is built in [examples/recursion/src/key.rs:3-14](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/examples/recursion/src/key.rs#L3-L14).

## Witness and proof sizes

| Program | Child rate | Leaf bytes | Root bytes | Packed root words | log₂ root words after padding | Root Keccak calls | Root tiles |
|---|---:|---:|---:|---:|---:|---:|---:|
| Self-recursive | 1/4 | 215,337 | 313,297 | 16,541,078 | 24 | 98,046 | 991 |
| Fixed | 1/2 | 302,497 | 277,633 | 19,203,158 | 25 | 118,714 | 872 |
| Fixed | 1/4 | 211,705 | 308,609 | 15,764,266 | 24 | 92,965 | 848 |

All leaves use a 2²⁴-word domain. Proof bytes exclude headers, counts,
public rows and the carried claim.

## Measurements

Each process stages 15 siblings and warms up once. In each measured trial
it proves the first leaf again and uses that proof in the new root. The
paired time is the median of five per-trial sums. Each timer includes
witness generation, packing and proving. Input loading, sorting, key setup,
staging and verification are excluded. Every generated proof verified.
Final verification includes deciding both carried openings. See
[examples/xmss/examples/root.rs:70-122](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/examples/xmss/examples/root.rs#L70-L122),
[src/programs/xmss_root/mod.rs:252-266](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/src/programs/xmss_root/mod.rs#L252-L266) and
[examples/recursion/src/main.rs:182-213](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/examples/recursion/src/main.rs#L182-L213).

Fixed key setup took 7.29–7.33 s once per process. Peak RSS across the
entire process was 4.35–4.60 GiB for the fixed program and 3.27–3.56 GiB
for the control. The paired samples below are in milliseconds.

| Program | Cores | Child rate | 1 | 2 | 3 | 4 | 5 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Self-recursive | 10 | 1/4 | 1,602.6 | 1,619.9 | 1,601.1 | 1,603.3 | 1,590.0 |
| Self-recursive | 24 | 1/4 | 999.1 | 999.4 | 1,006.5 | 995.9 | 1,000.1 |
| Fixed | 10 | 1/2 | 1,740.0 | 1,735.8 | 1,747.0 | 1,739.8 | 1,742.0 |
| Fixed | 10 | 1/4 | 1,667.1 | 1,665.0 | 1,667.8 | 1,665.1 | 1,666.7 |
| Fixed | 24 | 1/2 | 1,094.2 | 1,086.3 | 1,084.7 | 1,089.2 | 1,085.3 |
| Fixed | 24 | 1/4 | 1,059.2 | 1,053.9 | 1,048.4 | 1,046.0 | 1,041.2 |

## Reproduction

The runs used Linux on an AMD EPYC 7443P (AVX2, no GFNI), one worker per
physical core, jemalloc in both programs and the same sorted groups.
Use the historical 20,800-signer file and set `records` to its path as in
[docs/benchmarks/recursion.txt:153-172](https://github.com/morgana-gpt/zoltraak/blob/b8df6126d24f3fbb94283c1fcab8feae4406d673/docs/benchmarks/recursion.txt#L153-L172).
Run from the repository root at the revision linked above.

```sh
export RUSTUP_TOOLCHAIN=nightly-2026-12-09
export RUSTFLAGS="-C target-cpu=native"
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo xtask codegen xmss
cargo build --release --locked --manifest-path examples/xmss/Cargo.toml --features xmss-root --example root
cargo xtask codegen recursion
cargo build --release --locked --manifest-path examples/recursion/Cargo.toml
for n in 10 24; do
    for rate in 1 2; do
        /usr/bin/time -v taskset -c "0-$((n-1))" examples/xmss/target/release/examples/root 1300 "$n" "$records" 5 "$rate"
    done
done
for n in 10 24; do
    /usr/bin/time -v taskset -c "0-$((n-1))" examples/recursion/target/release/recursion "$n" 1300 16 5 0 0 "$records"
done
```
