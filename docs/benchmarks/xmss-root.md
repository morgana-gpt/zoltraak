# One XMSS leaf and a fixed root over sixteen proofs

On 24 cores the fastest fixed configuration took **1,148.6 ms** for one
fresh 1,300-signature leaf and the root covering all 20,800 signatures.
Use child WHIR rate **1/4** for this workload. The default 1/2 matches the
standalone XMSS application and minimizes the measured leaf time. At 1/4
a leaf takes 39.7 ms longer, but the root takes 89.6 ms less. All roots
use rate 1/2. The child rate is fixed when the root key is built.

The **fixed** program verifies 16 standalone XMSS proofs in the affine DSL.
The **self-recursive** control uses the affine DSL for XMSS and public rows
and the legacy word DSL for the recursive verifier. The padded control
changes only the minimum root width from its natural 24 bits to 25.

## Median time in milliseconds

| Program | Cores | Child rate | Leaf | Root | Leaf + root | Final verification |
|---|---:|---:|---:|---:|---:|---:|
| Self-recursive | 10 | 1/4 | 721.7 | 886.3 | **1,608.0** | 330.8 |
| Self-recursive | 24 | 1/4 | 398.2 | 602.2 | **1,001.3** | 334.6 |
| Self-recursive, padded | 24 | 1/4 | 398.6 | 623.8 | **1,027.4** | 339.9 |
| Fixed | 10 | 1/2 | 631.7 | 1,248.2 | **1,882.7** | 44.9 |
| Fixed | 10 | 1/4 | 721.3 | 1,099.2 | **1,821.4** | 44.8 |
| Fixed | 24 | 1/2 | 346.9 | 851.1 | **1,201.7** | 46.3 |
| Fixed | 24 | 1/4 | 386.5 | 761.5 | **1,148.6** | 45.7 |

At 1/4 the fixed program took 13.3% longer to prove on 10 cores and
14.7% longer on 24 cores than the self-recursive control. Final verification
was about 7.3× faster on 24 cores. These are whole-program comparisons.
The fixed program uses separate V-SPARK keys for the leaf and root. The
self-recursive control uses one naive matrix key. The effects of the DSL,
the matrix representation and the topology cannot be separated here.

- The two fixed keys are built in [examples/xmss/src/lib.rs:11-17](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/examples/xmss/src/lib.rs#L11-L17) and [src/programs/xmss_root/mod.rs:158-178](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/programs/xmss_root/mod.rs#L158-L178).
- The control key is built in [examples/recursion/src/key.rs:3-14](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/examples/recursion/src/key.rs#L3-L14).

## Root size and the domain boundary

| Program | Child rate | Leaf bytes | Root bytes | Packed root words | log₂ root words after padding | Root Keccak calls | Root tiles |
|---|---:|---:|---:|---:|---:|---:|---:|
| Self-recursive | 1/4 | 215,337 | 313,297 | 16,541,078 | 24 | 98,046 | 991 |
| Self-recursive, padded | 1/4 | 215,337 | 268,305 | 16,541,078 | 25 | 98,046 | 991 |
| Fixed | 1/2 | 302,497 | 288,705 | 22,362,308 | 25 | 118,714 | 910 |
| Fixed | 1/4 | 211,705 | 277,201 | 18,734,456 | 25 | 92,965 | 874 |

All leaves use a 2²⁴-word domain. At 1/4 the fixed root makes 5,081 fewer
Keccak calls than the control. Its proof stream is 11.5% smaller
than the natural control and 8,896 bytes larger than the padded control.
It still needs **1,957,240 fewer packed words** (10.45%) to fit in 2²⁴.
Both fixed configurations therefore use 2²⁵. On 24 cores padding the
control alone added 21.6 ms to its root time. At the same domain width
the fixed root still took 137.7 ms longer.
Proof bytes exclude headers, counts, public rows and the carried claim.

## Where the extra words come from

Each child tile needs a shape check. The control decodes each small integer
into a word of Boolean flags. The fixed port builds the same selectors using
a general field equality table. It splits the low branch into two 64-bit
limbs, so later products involving that branch allocate 128 witness bits
even when the values are Boolean. The affine DSL supports one-bit products.

- Compare [src/dsl/legacy/typed_layout.rs:149-179](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/dsl/legacy/typed_layout.rs#L149-L179) with [src/programs/xmss_root/field.rs:351-362](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/programs/xmss_root/field.rs#L351-L362) and [src/programs/xmss_root/field.rs:387-392](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/programs/xmss_root/field.rs#L387-L392).
- Product selection depends on the declared operand widths in [src/programs/xmss_root/field.rs:143-162](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/programs/xmss_root/field.rs#L143-L162). The result reserves that width in [src/dsl/build/mod.rs:416-429](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/dsl/build/mod.rs#L416-L429).

The tile check builds three 5-bit tables and two 6-bit tables. At level
j starting from zero, only one of the 2ʲ prior selectors still has a
one-bit representation after the first split. This gives 3 × 26 + 2 × 57
= 192 wide products per tile inside the tables alone. The flags also
feed alignment and offset checks in [src/programs/aggregate/shape.rs:91-165](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/programs/aggregate/shape.rs#L91-L165).

Earlier diagnostic logs showed 40,150 witness bits (628 words) per
tile check for the fixed program and 42 words for the control. At roughly
3,800 child tiles that difference amounts to about 2.2 million words.
Those profiles used different inputs. This estimates the scale of the
problem. The measurements here precede any change to the selector logic.

## Measurements

Each process stages 15 siblings and warms up once. In each measured trial
it proves the first leaf again and uses that proof in the new root. The
paired time is the median of five per-trial sums. Each timer includes
witness generation, packing and proving. Input loading, sorting, key setup,
staging and verification are excluded. Every generated proof verified.
Final verification includes deciding both carried openings. See
[examples/xmss/examples/root.rs:70-122](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/examples/xmss/examples/root.rs#L70-L122),
[src/programs/xmss_root/mod.rs:252-266](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/src/programs/xmss_root/mod.rs#L252-L266) and
[examples/recursion/src/main.rs:182-213](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/examples/recursion/src/main.rs#L182-L213).

Fixed key setup took 11.28–11.76 s once per process. Peak RSS across the
entire process was 6.75–6.92 GiB for the fixed program and 3.31–3.63 GiB
for the control. The paired samples below are in milliseconds.

| Program | Cores | Child rate | 1 | 2 | 3 | 4 | 5 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Self-recursive | 10 | 1/4 | 1,614.5 | 1,610.0 | 1,608.0 | 1,596.2 | 1,600.8 |
| Self-recursive | 24 | 1/4 | 1,003.7 | 1,001.3 | 1,005.6 | 995.7 | 998.1 |
| Self-recursive, padded | 24 | 1/4 | 1,029.6 | 1,027.4 | 1,030.4 | 1,019.5 | 1,020.4 |
| Fixed | 10 | 1/2 | 1,882.7 | 1,875.9 | 1,901.8 | 1,889.8 | 1,878.1 |
| Fixed | 10 | 1/4 | 1,836.9 | 1,821.4 | 1,817.6 | 1,822.2 | 1,813.3 |
| Fixed | 24 | 1/2 | 1,205.3 | 1,192.9 | 1,201.7 | 1,205.6 | 1,189.2 |
| Fixed | 24 | 1/4 | 1,162.6 | 1,148.0 | 1,148.6 | 1,143.5 | 1,162.2 |

## Reproduction

The runs used Linux on an AMD EPYC 7443P (AVX2, no GFNI), one worker per
physical core, jemalloc in both programs and the same sorted groups.
Use the historical 20,800-signer file and set `records` to its path as in
[docs/benchmarks/recursion.txt:153-172](https://github.com/morgana-gpt/zoltraak/blob/ebc125069d99116a6560a430c24cb494d5684a5c/docs/benchmarks/recursion.txt#L153-L172).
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
/usr/bin/time -v taskset -c 0-23 examples/recursion/target/release/recursion 24 1300 16 5 0 25 "$records"
```
