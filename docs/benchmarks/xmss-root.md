# One XMSS leaf and a fixed root over sixteen proofs

These are historical runs. See the [current comparison](recursive-dsl.md)
for both roots on the affine DSL with parallel folds.

## Parallel linear sumcheck and V-SPARK transpose

One 1,300-signature leaf and the root over all 16 proofs took **900.7 ms**
on 24 cores, down from **1,045.7 ms**. The fixed program kept its affine
DSL, bit columns, V-SPARK keys and child WHIR rate of 1/4 throughout.
The root used rate 1/2. Its 15,764,266 packed words, 92,965 Keccak calls,
848 tiles and 308,609 proof bytes stayed unchanged.

Each row gives median milliseconds over seven timed trials following
one warmup. The paired column uses the sum within each trial. The timing
includes witness generation, packing and proving. The harness verifies
every proof outside the proving timer. See
[examples/xmss/examples/root.rs:70-122](https://github.com/morgana-gpt/zoltraak/blob/06dc6c7529f643043fcd407ffb3221b3eba9a2bb/examples/xmss/examples/root.rs#L70-L122).

| Cores | Change | Leaf | Root | Leaf + root | Final verification |
|---|---|---:|---:|---:|---:|
| 24 | Baseline | 390.6 | 654.4 | 1,045.7 | 44.0 |
| 24 | Parallel sumcheck | 387.4 | 531.2 | 918.4 | 42.8 |
| 24 | Parallel sumcheck and transpose | 389.7 | 511.0 | 900.7 | 43.3 |
| 10 | Baseline | 722.4 | 938.6 | 1,661.3 | 43.5 |
| 10 | Parallel sumcheck | 721.3 | 830.5 | 1,550.1 | 43.0 |
| 10 | Parallel sumcheck and transpose | 724.1 | 812.0 | 1,538.3 | 43.2 |

Peak process RSS rose from 4.53 to 4.67 GiB on 24 cores and from 4.48
to 4.81 GiB on 10 cores. These are single process peaks including key
construction, sibling proofs and memory retained by jemalloc.

The baseline allocated the full affine selector dimension and folded
each component in sequence. See [src/verifier/prover/open.rs:38-100](https://github.com/morgana-gpt/zoltraak/blob/f689d79a4a85f662f0602ef67f29fa7230f7548b/src/verifier/prover/open.rs#L38-L100).

The first change keeps the two affine constants separate. After the
selector challenge r and a prefix x of the column challenges, the dense
terms have coefficient 1 + r. The constants contribute only at column
zero with coefficient r · eq(x, 0). Each worker folds a block of the two
dense vectors and immediately computes its contribution to the next
round. The folded witness already supplies the column evaluation needed
at the end. See [src/verifier/prover/open/columns.rs:95-178](https://github.com/morgana-gpt/zoltraak/blob/ca5a333ee89ced999dbd664cf576cc31f08aaec8/src/verifier/prover/open/columns.rs#L95-L178)
and [src/verifier/prover/open.rs:41-67](https://github.com/morgana-gpt/zoltraak/blob/ca5a333ee89ced999dbd664cf576cc31f08aaec8/src/verifier/prover/open.rs#L41-L67).

The second change partitions the V-SPARK transpose by live output
column. Each worker writes to a disjoint range. A packed placement that
crosses a range boundary keeps the original basis powers on both sides.
The forward product shares this layout. See
[src/verifier/vspark/products.rs:217-258](https://github.com/morgana-gpt/zoltraak/blob/06dc6c7529f643043fcd407ffb3221b3eba9a2bb/src/verifier/vspark/products.rs#L217-L258).

### Root contraction in milliseconds

These stage medians come from separate diagnostic runs with local timers.
The 24-core runs and the optimized 10-core run used seven measured trials.
The 10-core baseline used five. Independently calculated medians can
differ from the sum of the rows.

| Stage | 24 before | 24 after | 10 before | 10 after |
|---|---:|---:|---:|---:|
| Witness projection | 13.67 | 13.87 | 23.72 | 24.00 |
| Row weights | 0.62 | 0.62 | 0.64 | 0.62 |
| V-SPARK transpose | 23.43 | 3.18 | 23.54 | 3.71 |
| Prepare column vectors | 28.88 | 3.07 | 28.32 | 3.68 |
| Affine selector and column rounds | 84.65 | 6.46 | 81.15 | 7.22 |
| Component rounds and final openings | 6.35 | 0.01 | 6.31 | 0.01 |
| Full contraction | 157.56 | 27.21 | 163.79 | 39.15 |

On 24 cores, the dense rounds now take about 1.3% of root proving time.
Witness projection is the largest remaining part of the contraction.
At both core counts the 16 leaf transcripts and root transcript matched
the baseline byte for byte. The dense reference test also checks ragged
lengths, empty columns and constants. A separate test compares both
V-SPARK products to the explicit matrix across a block boundary. See
[src/verifier/prover/open/columns.rs:182-261](https://github.com/morgana-gpt/zoltraak/blob/06dc6c7529f643043fcd407ffb3221b3eba9a2bb/src/verifier/prover/open/columns.rs#L182-L261) and
[tests/sparse.rs:284-323](https://github.com/morgana-gpt/zoltraak/blob/06dc6c7529f643043fcd407ffb3221b3eba9a2bb/tests/sparse.rs#L284-L323).

### Reproducing the three runs

Use the signer records and build settings in
[docs/benchmarks/xmss-root.md:120-131](https://github.com/morgana-gpt/zoltraak/blob/f689d79a4a85f662f0602ef67f29fa7230f7548b/docs/benchmarks/xmss-root.md#L120-L131) on each revision linked
above. These runs used the same generated XMSS kernels on an AMD EPYC
7443P with one worker per physical core. Use the following command after
building the fixed root.

```sh
for n in 10 24; do
    taskset -c "0-$((n-1))" examples/xmss/target/release/examples/root 1300 "$n" "$records" 7 2
done
```

| Cores | Change | Paired trial times (ms) |
|---|---|---|
| 24 | Baseline | 1045.7, 1041.6, 1042.8, 1044.4, 1046.0, 1049.6, 1048.9 |
| 24 | Parallel sumcheck | 919.2, 930.0, 917.3, 917.9, 916.9, 918.4, 922.5 |
| 24 | Parallel sumcheck and transpose | 902.9, 899.7, 920.1, 900.7, 907.8, 898.3, 896.7 |
| 10 | Baseline | 1660.6, 1657.8, 1666.8, 1666.5, 1656.8, 1664.6, 1661.3 |
| 10 | Parallel sumcheck | 1555.2, 1550.1, 1552.8, 1546.5, 1549.5, 1554.6, 1550.1 |
| 10 | Parallel sumcheck and transpose | 1537.9, 1533.1, 1537.3, 1538.7, 1550.7, 1548.3, 1538.3 |

## Earlier selector and child rate experiments

Before the parallel sumcheck and transpose changes, the fastest fixed
configuration on 24 cores took **1,048.4 ms** for one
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
