# XMSS with independent integer multiplication calls

## Reproduction

From the repository root after generating the standard XMSS witness kernels, on a machine with logical CPU 1 available, run the following. The arguments are signature count, timed trials, profiled trials and one or more multiplication counts.

```sh
cargo xtask codegen
export RUSTFLAGS='-C target-cpu=native' RAYON_NUM_THREADS=1
cargo build --locked --release --features bench --example xmss_bitz --example bitz_padding
taskset -c 1 target/release/examples/bitz_padding > padding.csv
taskset -c 1 target/release/examples/xmss_bitz 8 24 9 1023 1024 1025 511 512 513 778 779 > sweep.jsonl
python3 examples/xmss_bitz/summarize.py < sweep.jsonl
for n in 10 11; do
    taskset -c 1 target/release/examples/xmss_bitz "$n" 6 9 1024 > "keccak-$n.jsonl"
    python3 examples/xmss_bitz/summarize.py < "keccak-$n.jsonl"
done
```

The measurements in results.csv use one pinned AMD EPYC 7443P core, Jemalloc and a single worker. The fixture varies the last authentication sibling and checks each signature natively. A seeded generator selects ordinary components with replacement. Each new port applies to every live instance of its component. The prover supplies independent pseudorandom operands and computes the eight-limb product by schoolbook multiplication. The new words are native columns. Converting Boolean callers to mixed frames requires a zero native constraint. XMSS itself never consumes a product.

Each trial rotates the order of four cases after one discarded warmup. Inputs change each trial, including the XMSS fixture offset. Keys are reused. Prover time excludes program compilation, witness construction, packing, the input clone and verification. Every execution proof is verified outside the timer.

* Base is unchanged XMSS.
* Mixed adds the new calls and authenticates the products through the shared opening.
* Copy keeps the same caller and callee words and tuple maps as mixed while disabling the arithmetic check in a benchmark-only key. It is an intentionally weaker statement.
* Isolated runs the adapted prime zerocheck, integer fold and GKR on the same gathered batch with a synthetic seed and a fresh workspace per batch. Its terminal query is checked against the standalone verifier and still requires authentication. The separate time is the sum of base and isolated within each trial.

The harness checks that words increase by 32 per call, the storage blocks exactly cover the requested count, the standalone terminal query spans the padded domain, and both provers run exactly one GKR per batch. For a padded batch of P products and C columns the logical binary trees contain 1024P leaves and 1024P − C internal nodes. Each group of 16 columns spans 2^(k−6) instances, where k is the log of the BitZ row count. The active_slots column rounds live instances up to this group size. It measures how many slots enter the heavy GKR kernels. The low layers use lookup tables.

## Reading the CSV

Times are milliseconds except fields ending in _us. Each timing column is a median over the indicated trials unless marked mean, standard error (se) or median absolute deviation (mad). Differences are paired before summarizing. Bytes are median proof sizes. The untraced delta is mixed minus separate. WHIR nonce search varies substantially with the transcript. Repeating the same input would repeat that search. Use delta_se to judge uncertainty in mean_delta.

The traced stage totals add scatter, commitment, Mul256 reduction, Keccak prefix, common quadratic layer, universal contraction and initial tiling. They exclude out-of-domain sampling and the final PCS opening, reported separately for the latter. These totals help attribute overhead without most of the nonce timing noise. The copy_delta and extra columns compare stage totals for copy minus base and mixed minus base minus traced isolated. The bus_delta measures only product preparation including the upper tuple tree. It excludes shared rounds and PCS work.

Keccak time combines the paired prefix with the packed base, subtracting the callback into the shared constraint rounds. Mul256 time covers all reductions through the binary row opening. The to_binary column ends at the standalone boundary. Both per-call figures exclude common commitment and opening costs. Keccak includes cache construction and local endpoint work. Timers are nested, so GKR is already included in Mul256.

## Effect of a single padded reduction

The [earlier sweep](https://github.com/morgana-gpt/zoltraak/blob/3d164dc2cd339fa66ca9b15fa54913a810823697/examples/xmss_bitz/results.csv#L1-L11) ran a fresh prime sumcheck and GKR per storage block. All current measurements use one of each per nonempty batch. With eight XMSS verifications and 800 Keccak calls, 1,023 products now take 13.18 ms for the reduction, down from 20.34 ms. Standalone proof size falls from 43,872 to 10,352 bytes. At 1,024 calls the reduction takes 13.16 ms. The physical commitment still holds 32 extra words per live product, 16 at each endpoint.

At 1,024 products, unchanged XMSS took 105.53 ms and isolated BitZ took 12.74 ms. The median of the paired sums was 118.25 ms versus 133.43 ms for mixed. The mean paired difference was 10.77 ms with an 8.07 ms standard error. This sample does not resolve a small end-to-end penalty. The traced stages excluding the variable opening and OOD costs give a steadier 4.11 ms median overhead, including 3.49 ms in the copy-only control.

The direct copy arithmetic is 32 extension-by-base products per call, plus XORs, two reductions, amortized slot constants and two tuple leaves. At 1,024 calls this gives 32,768 useful lane products. Using 3.4 ns for a full tower multiplication from the [earlier calibration](https://github.com/morgana-gpt/zoltraak/blob/7d472843985310367d1793dfb35c1d69f1d0beb5/bitz/results/v5-20.csv#L1-L5) gives a rough scale of 0.11 ms. The actual product preparation delta was 0.10 ms. Additional memory, commitment and common rounds explain why the broader copy-only control costs more.

## Dense padding control

The supplementary run uses 15 paired measurements per count after warmup. Within each pair the same padded input is proved twice, alternating order. The dense arm treats every zero instance as live. The optimized arm skips identity trees. Each arm gets a fresh workspace. The benchmark checks equality of proof bytes and terminal queries, then verifies the common proof. The reported times cover only the GKR span.

| Live calls | Formal slots | Active slots | Dense GKR ms | Skipping GKR ms |
|---:|---:|---:|---:|---:|
| 513 | 1,024 | 576 | 11.62 | 6.92 |
| 779 | 1,024 | 832 | 11.35 | 9.33 |
| 1,023 | 1,024 | 1,024 | 11.15 | 11.15 |
| 1,024 | 1,024 | 1,024 | 11.16 | 11.16 |
| 1,025 | 2,048 | 1,152 | 22.91 | 13.44 |
| 2,049 | 4,096 | 2,304 | 45.92 | 26.48 |

At 1,025 calls, skipping cuts GKR time by 41% against dense padding. The partly filled group still processes 127 unused slots. The mixed benchmark's full reduction at that count takes 16.27 ms, up from 13.81 ms in the previous two-block approach. The next power of two also changes the matrix shape and increases the prime sumcheck, transcript and column work. The proof has a single reduction for every nonempty batch.

At 778 versus 779 calls, the commitment domain doubles and commitment time rises from 3.73 to 5.64 ms. GKR stays near 9.5 ms for both. At 800 permutations and 1,024 products, the dedicated Keccak and multiplication costs are 36.65 and 12.85 µs per call. At 1,000 and 1,100 permutations Keccak costs 29.24 and 32.54 µs respectively. The [Keccak cache](https://github.com/morgana-gpt/zoltraak/blob/7d472843985310367d1793dfb35c1d69f1d0beb5/src/verifier/prover/chi/cache.rs#L19-L22) processes groups of 256 calls.
