# Permutation benchmark over GF(2^128)

This is a standalone Rust experiment. Both arms use the same packed Mosaic,
RingSwitch and Ligerito prover and verifier from
[twist-vs-spice-char2 at d8b0b66](https://github.com/levs57/twist-vs-spice-char2/tree/d8b0b663dbfec35911a8e5fe21f09c83b1d8b6e4).
The Cargo lockfile pins the reference and its dependencies. The measurements
apply to this backend. Zoltraak's WHIR backend is outside this experiment.

## Results

**Use the grand product for standalone large random 64-bit permutations on
this stack.** At 2^20 rows, the best measured sparse configuration took
61% longer than GP1 and 43% longer than GP2. Its proof was 1.8% smaller
than GP1 on seed 57. A binding to the routing map itself could still be a
reason to choose the sparse approach.

AMD EPYC 7443P, boost disabled, native release build, Linux CPU affinity
0–7, two warmups then ten measurements per arm, seed 57. Median prover
milliseconds including packing, commitment, argument and openings follow.
Twist is the lowest median among tested chunk counts at each size.

| Rows | Twist | Chunks in bits | GP1 | GP2 | Twist / GP1 |
|---:|---:|---|---:|---:|---:|
| 4,096 | 6.89 | 4+4+4 | 6.67 | 7.73 | 1.03 |
| 65,536 | 20.57 | 4+4+4+4 | 18.70 | 21.78 | 1.10 |
| 262,144 | 49.62 | 4+4+4+3+3 | 42.10 | 48.40 | 1.18 |
| 1,048,576 | 156.18 | 4+4+3+3+3+3 | 97.07 | 109.40 | 1.61 |

GP1 won at all four sizes. Twist beat GP2 on the smaller two sizes. At
2^18 the 1.22 ms difference versus GP2 is smaller than either arm's MAD.
There is no precise crossover estimate from this grid.

### Cost at 1,048,576 rows

Medians of per-sample phase sums, in ms except bytes. The argument includes
the terminal claim construction. Openings include both Mosaic and PCS work.

| Arm | Pack + commit | Argument | Openings | Prover MAD | Verify | Proof bytes |
|---|---:|---:|---:|---:|---:|---:|
| Twist d6 | 26.42 | 72.69 | 56.69 | 5.98 | 20.17 | 323,088 |
| GP1 | 25.19 | 11.67 | 60.88 | 2.52 | 21.19 | 329,168 |
| GP2 | 23.76 | 22.03 | 61.14 | 5.05 | 22.88 | 336,720 |

The sparse address reduction took 7.87 ms and the fused row sumcheck
64.87 ms. The latter dominates the gap. At these sizes optimizing the
commitment alone cannot close it. Five uniform 4-bit chunks cost 247.70 ms
because of padding. Six balanced chunks cut that by 37%. Seven took
167.27 ms. The per-row allocation and every phase are in the JSONL files.

Sensitivity checks at 2^20, two warmups and five measurements per arm,
retained the ordering. Affinity covered CPUs 0 through threads minus one.

| Threads | Seed | Twist d6 | GP1 | GP2 |
|---:|---:|---:|---:|---:|
| 1 | 57 | 775.22 | 462.63 | 536.89 |
| 8 | 123 | 154.65 | 94.24 | 106.02 |
| 16 | 57 | 141.39 | 92.48 | 102.49 |

These are repeated timings of fixed inputs on one host. The panels do not
test amortization across multiple columns, reuse of M, or structured shuffles.

## Reproduction

Run from this directory with Rust 1.98.1, Python 3 and Linux taskset.
The suite uses CPUs 0 through 15. Choose a new output directory.

```sh
./run.sh rerun
python3 summarize.py results/*.jsonl
```

For one size, the arguments are log2(rows), Rayon threads, warmups, repeats,
and the SplitMix64 seed. Use the same native CPU flags when building and testing.

```sh
RUSTFLAGS='-C target-cpu=native' cargo build --locked --release
taskset -c 0-7 target/release/permutation-bench 20 8 2 10 57
```

The fixture uses random 64-bit A and a Fisher-Yates shuffle p. It sets
B[i] = A[p[i]]. Both methods prove a claim y = B~(r) on this same data.
Each draws its own r after commitment. No commitment, inverse permutation,
proof or opening is cached across repetitions. Each method verifies every
warmup and measurement and recomputes y using a separate dense MLE routine.
Runs are sequential and the starting method rotates after each pass.

Times are wall-clock milliseconds. The prover includes packing, committing,
the argument, Mosaic batching and the packed PCS opening. It excludes setup,
generating A/p/B, evaluating the supplied claim y, verification, counting
bytes, and final destruction of the proof and input buffer. The transcript
binds y before the argument. Bytes count the Merkle root, field messages,
Mosaic, ring switching and serialized Ligerito proof, excluding the incoming
claim, implicit dimensions and transport framing. Reported statistics are
medians per column, so phase medians need not sum to the total. MAD is the
median absolute deviation of total time. The ratio uses GP1 as denominator.

## What is proved

Both arms commit one packed bit table including A. A word claim opens its
64 polynomial-basis bits at six extra fixed coordinates with a constant
scale. The bit PCS profile is provable-120, log rate 2. All the openings in
each arm are batched, including the final claims required by the argument.

**Twist-style sparse permutation.** M is private and committed via d
one-hot address chunks C_h, each of width 2^b_h. There is no committed B.
The read-only specialization needs no increments, timestamps or RAM state.
It uses two sumchecks.

1. Define W[j] = sum_i eq(r,i) M[i,j]. Prove y = sum_j A[j] W[j]
   with a quadratic sumcheck over addresses. Its endpoint gives A~(z)
   and W~(z). Open A at z.
2. Split z into z_h and write F_h(i) = C_h(z_h,i),
   G_h(i) = C_h(1+z_h,i), P(i) = product_h F_h(i). Draw gamma and
   independent nonzero eps_h after binding the first endpoint. Prove

```text
sum_i ((eq(r,i) + gamma) P(i) + eq(r,i) sum_h eps_h F_h(i) G_h(i))
  = W~(z) + gamma + sum_h eps_h product_{x in z_h} x (1+x).
```

   This degree d+1 sumcheck ends at one row point t. Open all 2d chunk
   evaluations there. The mirror identities follow the
   [Twist v2 one-hot test](https://github.com/levs57/twist-vs-spice-char2/blob/d8b0b663dbfec35911a8e5fe21f09c83b1d8b6e4/docs/soundness-twist.md).
   The extra gamma term checks column coverage at z. In characteristic two
   a column sum of one implies an odd, positive number of selected rows.
   Exactly N unit rows across N columns then force every count to be one.
   This is important even when A has repeated values.

**Grand product.** Commit B alongside A. Open B~(r) = y and compare
product_i (shift+A[i]) with product_i (shift+B[i]) via two batched radix-four
GKR trees. Check equality of roots and open both leaf evaluations at the
resulting shared point after removing the shift. GP2 repeats with a fresh
shift, batching all five claims into one opening. GP1 uses three claims.

These are different witnesses for multiset equality. GP does not enforce a
particular external routing map. The Twist arm binds a private permutation.
Neither test proves a public prescribed permutation. A single uniform shift
has a multiset collision bound of at most (N-1)/2^128, roughly 2^-108 at
2^20 rows. Two independent shifts square that term. This comparison does
not claim equal composed security. Sumcheck, batching, Fiat-Shamir and PCS
errors also matter. This is experimental benchmark code, without a security audit.

## Optimization choices

* Reuse the reference's packed commitment and opening kernels, generated-first
  product sumcheck and lean-grandproduct implementation with fused creation
  of the first tree levels. Use native CPU features and thin LTO.
* Adapt the Twist v2 cycle prover's split equality tables, delayed reductions,
  paired carryless multiplication, pre-scaled mirrors, first-round pair tables,
  challenge-bound lookups and parallel folds. The mirror products need only
  two endpoints and the leading coefficient. Extrapolate the extra degree
  after summing over rows. The fused column check adds no separate opening.
* Write packed one-hot words directly into their Mosaic placements.
  Scatter 32-bit inverse indices and gather split equality values in parallel
  instead of randomly updating 128-bit weights. This specialization assumes
  a valid permutation for the honest prover. The verifier independently checks
  coverage and never reads the inverse or input tables.
* Balance chunks to minimize the sum of their widths at fixed d. For 20
  address bits, five 4-bit chunks use 80 bits per row. Together with A this
  rounds from 144 to 256 bits. Two 4-bit and four 3-bit chunks use 64 bits,
  giving 128 bits with A, exactly the GP allocation. A seventh chunk saves
  populated bits but cannot lower the allocation further.
