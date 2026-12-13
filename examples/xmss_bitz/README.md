# XMSS with independent integer multiplication calls

## Reproduction

From the repository root after generating the standard XMSS witness kernels, on a machine with logical CPU 1 available, run the following. The arguments are signature count, timed trials, profiled trials and one or more multiplication counts.

```sh
cargo xtask codegen
export RUSTFLAGS='-C target-cpu=native' RAYON_NUM_THREADS=1
cargo build --locked --release --features bench --example xmss_bitz
taskset -c 1 target/release/examples/xmss_bitz 8 24 9 511 512 513 778 779 1023 1024 1025 > sweep.jsonl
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
* Isolated runs the adapted prime zerocheck, integer fold and GKR on the exact mixed tiles with synthetic seeds and a fresh workspace per batch. Its terminal queries are checked against the standalone verifier. They still require authentication. The separate time is the sum of base and isolated within each trial.

The harness checks that words increase by 32 per call, the nonempty dyadic blocks exactly cover the requested count, each standalone terminal query covers exactly the live bits, and both provers run one GKR per block. For a block of m products and C columns the logical binary trees contain 1024m leaves and 1024m − C internal nodes. The low layers use lookup tables. These counts describe geometry, not field operation counts.

## Reading the CSV

Times are milliseconds except fields ending in _us. Each timing column is a median over the indicated trials unless marked mean, standard error (se) or median absolute deviation (mad). Differences are paired before summarizing. Bytes are median proof sizes. The untraced delta is mixed minus separate. WHIR nonce search varies substantially with the transcript. Repeating the same input would repeat that search. Use delta_se to judge uncertainty in mean_delta.

The traced stage totals add scatter, commitment, Mul256 reduction, Keccak prefix, common quadratic layer, universal contraction and initial tiling. They exclude out-of-domain sampling and the final PCS opening, reported separately for the latter. These totals help attribute overhead without most of the nonce timing noise. The copy_delta and extra columns compare stage totals for copy minus base and mixed minus base minus traced isolated. The bus_delta measures only product preparation including the upper tuple tree. It excludes shared rounds and PCS work.

Keccak time combines the paired prefix with the packed base, subtracting the callback into the shared constraint rounds. Mul256 time covers all reductions through the binary row opening. The to_binary column ends at the standalone boundary. Both per-call figures exclude common commitment and opening costs. Keccak includes cache construction and local endpoint work. Timers are nested, so GKR is already included in Mul256.

## What the measurements show

For eight XMSS verifications, the baseline has 800 permutations and 106,148 witness words. At 1,024 products, eight distinct caller components each gained a port. The baseline and mixed proofs took 105.84 and 129.97 ms at the median. Standalone BitZ took 12.82 ms. The median of the paired base + standalone times was 118.72 ms. The mean paired difference between mixed and separate was +4.29 ms with a 9.19 ms standard error. This sample does not resolve a small end-to-end penalty. The disjoint traced stages give a more stable +4.19 ms median overhead, including +3.40 ms in the copy-only control.

| Products | Blocks | Mixed GKR ms | Isolated GKR ms | Mul256 reduction ms | Mixed commitment ms |
|---:|---:|---:|---:|---:|---:|
| 511 | 9 | 7.88 | 7.90 | 12.89 | 3.73 |
| 512 | 1 | 6.21 | 6.20 | 7.52 | 3.73 |
| 513 | 2 | 6.29 | 6.28 | 8.03 | 3.69 |
| 778 | 4 | 9.84 | 9.78 | 12.80 | 3.72 |
| 779 | 5 | 9.90 | 9.87 | 13.31 | 5.65 |
| 1,023 | 10 | 14.07 | 14.05 | 20.34 | 5.65 |
| 1,024 | 1 | 11.48 | 11.35 | 13.27 | 5.65 |
| 1,025 | 2 | 11.55 | 11.41 | 13.81 | 5.66 |

**GKR scales with live tiles.** From 1,024 to 1,025 the number of leaves increases by 1,024 and GKR time increases by 0.6%. Crossing from 778 to 779 increases the word count from 131,044 to 131,076, growing the commitment domain from 2¹⁷ to 2¹⁸. Commitment time increases by 52% while GKR changes by 0.06 ms. The GKR scratch uses half the bits in the largest live tile as its field element count ([bitz/src/gkr.rs:38–46](https://github.com/morgana-gpt/zoltraak/blob/7d472843985310367d1793dfb35c1d69f1d0beb5/bitz/src/gkr.rs#L38-L46)).

**Fragmentation is expensive.** Ten blocks at 1,023 take 53% longer for the reduction than one block at 1,024. GKR accounts for 2.59 ms of that 7.07 ms difference. Each block also needs its own prime, sumcheck, transcript and row opening. Standalone proof bytes grow from 10,352 to 43,872. A useful next experiment is batching the small tail blocks or comparing one padded last block against repeated setup, accounting for authentication of the implicit zeros.

**Copy cost.** The two endpoints add 32 words per call, or 256 bytes. Each side compresses 16 native words into one randomized tuple fingerprint. This gives 32 extension-by-base products per call, plus XORs, two reductions, amortized slot constants and two additional leaves in the tuple product check. For 1,024 calls this is 32,768 useful lane products. Counting a full tower product at about 3.4 ns from the [earlier field calibration](https://github.com/morgana-gpt/zoltraak/blob/7d472843985310367d1793dfb35c1d69f1d0beb5/bitz/results/v5-20.csv#L1-L5) gives a rough arithmetic scale of 0.11 ms. The [native fingerprint kernel](https://github.com/morgana-gpt/zoltraak/blob/7d472843985310367d1793dfb35c1d69f1d0beb5/src/verifier/prover/tables.rs#L349-L357) uses eight-lane unreduced products, with possible tail lanes. The measured product preparation delta is 0.10 ms, about 0.8% of the 13.27 ms reduction. This narrow estimate omits common rounds, map layout changes, memory traffic, tiling and PCS costs. The broader 3.40 ms copy-only stage delta includes a 2.02 ms commitment increase.

**Per-call attribution.** At 800 permutations and 1,024 products the dedicated Keccak work averages 36.65 µs per call and Mul256 12.96 µs, including 11.21 µs in GKR. At 1,000 and 1,100 permutations with the same product count, Keccak costs 29.36 and 32.53 µs per call. The [Keccak cache](https://github.com/morgana-gpt/zoltraak/blob/7d472843985310367d1793dfb35c1d69f1d0beb5/src/verifier/prover/chi/cache.rs#L19-L22) allocates blocks of 256 calls. This explains why 800 and 1,000 calls both take about 29.3 ms, while 1,100 need a fifth block and about 35.8 ms. These are batch averages, not marginal prices for one more call.
