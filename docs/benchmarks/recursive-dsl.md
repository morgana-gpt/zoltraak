# Fixed and self-recursive XMSS roots on the affine DSL

The [current checkpoint](recursion-components.md) includes matched
timings, static sizes and measured call counts for all three programs.
The comparisons below track changes across earlier builds.

## Folding with V-SPARK images

The 16-child self-recursive fold fell from **82–84 ms to 43–46 ms**.
One fresh leaf plus the root fell from **1,032.3 to 988.4 ms** (4.2%).
Fixed recursion folds the smaller XMSS key. The fold there took under
6 ms on both builds and the paired median increased by 1.9 ms (0.2%).

| Topology | Fold products | V-SPARK ops in root | Leaf ms | Root ms | Paired ms | Paired A / B ms | Fold A / B ms | Root verify ms |
|:--|:--|--:|--:|--:|--:|--:|--:|--:|
| Self | Previous | 91,713 | 391.8 | 638.8 | 1,032.3 | 1,030.9 / 1,036.4 | 81.59 / 83.63 | 50.7 |
| Self | DAG products | 91,713 | 392.2 | 592.5 | 988.4 | 987.6 / 989.2 | 42.56 / 45.86 | 51.6 |
| Fixed | Previous | 75,058 | 380.5 | 489.1 | 870.3 | 870.0 / 871.1 | 5.84 / 5.89 | 41.4 |
| Fixed | DAG products | 75,058 | 380.5 | 490.6 | 872.2 | 871.7 / 875.8 | 5.65 / 5.67 | 41.8 |

Both topologies used the [same ordered 20,800 signatures](#reproduction)
on 24 physical cores. Block A ran self-recursion first, then fixed,
with the previous build first for each. Block B reversed all four runs.
Each process staged 15 proofs, warmed up, then proved five pairs. The
paired median is over ten individual sums of one fresh leaf and one
16-child root. Each fold number is the median of nine checked replays
on that process's warmup children. Key preparation, verification and the
replays are outside the paired timer. The root time includes its actual fold.

All 40 measured pairs verified. Both builds had identical component
call counts, tile counts, word counts, Keccak calls and proof lengths. The
self-recursive leaf and root were 215,145 and 270,817 bytes. The fixed
pair was 210,233 and 308,049 bytes. Peak RSS in MiB
in blocks A and B was 3,798 / 3,752 before and 3,802 / 3,730 after for
self-recursion, and 3,700 / 3,739 before and 3,874 / 3,726 after for fixed.

The new plans cost time at startup. In three separate starts per build
the median time from launching the self-recursion runner to its first
program summary rose from 5.140 to 5.585 s. This includes key construction
and reading the same signer file. For this check only, use two leaves of
two signatures each, one trial and the same 24 cores. The summary is printed
before the first proof at [examples/recursion/src/main.rs:85-122](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/examples/recursion/src/main.rs#L85-L122). The extra startup time corresponds
to about ten paired runs at the observed saving.

### Fold profile

In self-recursion the **dense tensor sumcheck took 28.75–29.52 ms**
(64–66% of the fold) and **V-SPARK products took 11.36–12.33 ms**
(25–27%). The column side of sumcheck alone accounted for 23.44–24.46 ms.
Folding the standalone XMSS key in the fixed topology took 1.34 ms for
the tensor sumcheck and 0.34–0.37 ms for V-SPARK.

Times are in milliseconds of wall time. Each row shows one median
replay. Forward measures the parallel batch as one interval.
The Keccak column includes the separate round matrix products and their
sumcheck. Transcript covers absorption and sampling during the rounds.
Other includes preparing claims and weights, the initial transcript,
padding and cleanup. Rounding can shift a row sum by a few microseconds.

| Run | Forward | Transpose | Row setup | Row rounds | Column setup | Column rounds | Keccak | Transcript | Other | Total |
|:--|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|
| Self A | 6.395 | 4.961 | 3.074 | 1.982 | 16.415 | 8.047 | 1.800 | 0.025 | 2.251 | 44.952 |
| Self B | 6.699 | 5.630 | 3.121 | 2.191 | 15.367 | 8.068 | 1.854 | 0.023 | 2.228 | 45.181 |
| Fixed A | 0.164 | 0.172 | 0.121 | 0.292 | 0.287 | 0.637 | 1.872 | 0.017 | 2.126 | 5.688 |
| Fixed B | 0.164 | 0.204 | 0.115 | 0.294 | 0.289 | 0.643 | 1.802 | 0.017 | 2.140 | 5.668 |

The largest cost in self-recursion is preparing the **first column block**.
The transpose has already finished. Each incoming weight gets a parallel
job that contracts the same 2,827,830 live values into a small table,
skipping groups with zero high weight. There are 16 fresh weights and a
shared neutral one. Later binding parallelizes across vectors. On the
column side only one vector remains, so this split gives a single job.
See [src/verifier/prover/fold/axis.rs:168-187](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/prover/fold/axis.rs#L168-L187) and
[src/verifier/prover/fold/axis.rs:198-220](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/prover/fold/axis.rs#L198-L220).
The rounds include binding, contractions at block boundaries and setting
up subsequent blocks. Setup includes constructing the first block and,
on the column side, releasing the old row data.

These were separate profiled runs on the same 16 × 1,300 signatures,
with two timed pairs after warmup. Order was self, fixed, fixed, self.
Set `RECURSION_STATS=1` on either runner. It verifies all nine profiled
replays against the expected folded pair and checks each proof byte for
byte against an ordinary proof. It then reports the replay in the middle
by total time, including the two subtotals. The ordinary proving path
uses the same computation with clock reads compiled out. See [examples/common/fold.rs:20-56](https://github.com/morgana-gpt/zoltraak/blob/3d5a810ebf318236ba5715b373b64915c19be9d6/examples/common/fold.rs#L20-L56)
and [src/verifier/prover/fold.rs:142-158](https://github.com/morgana-gpt/zoltraak/blob/3d5a810ebf318236ba5715b373b64915c19be9d6/src/verifier/prover/fold.rs#L142-L158).

### Encoded description versus fold cost

The ratio depends on the unit. The first ratio compares sparse entries
with unique dictionary operations. The second compares the bytes passed
to the two matrix hashes, including their eight-byte domain tags.
It excludes the common outer key metadata, hash padding and prover
schedules. These are input lengths, independent of the digest length.

| Key | Sparse entries | V-SPARK ops | Count ratio | Sparse bytes | V-SPARK bytes | Byte ratio |
|:--|--:|--:|--:|--:|--:|--:|
| Self-recursive | 11,781,095 | 91,713 | 128.5× | 565,492,576 | 3,030,440 | 186.6× |
| Fixed root | 10,114,075 | 75,058 | 134.8× | 485,475,616 | 2,524,640 | 192.3× |
| XMSS | 73,249 | 4,204 | 17.4× | 3,515,968 | 56,000 | 62.8× |

For this comparison a local counter recorded the length of every write
to [src/verifier/key.rs:8-23](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/key.rs#L8-L23) for each matrix domain.
The sparse encoding takes 16 bytes plus six 64-bit words per entry,
including the fixed Keccak port. See [src/verifier/matrix.rs:129-142](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/matrix.rs#L129-L142)
and [src/verifier/keccak.rs:27-57](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/keccak.rs#L27-L57). The V-SPARK encoding includes headers,
binary coordinates, multipliers, placements, constants and windows in
[src/verifier/vspark/identity.rs:6-57](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/vspark/identity.rs#L6-L57). The operation count includes only
binary coordinates, multipliers and placements, with shared definitions
counted once in [src/verifier/stats.rs:61-81](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/stats.rs#L61-L81).

The earlier fold already combined copies and coefficients in a projected
matrix. Both versions also perform the sumcheck over live output vectors.
The description ratio therefore overstates the work removed from folding.

### Which work changed

The fold evaluates T eq(c) for each incoming column point. A fresh claim
also weights the component coordinates by a second equality polynomial.
After the row rounds the prover evaluates Tᵀ eq(r) once at the shared row
point. The two products now take the points directly. The sumcheck still
works on the live output coordinates. Ordinary proving can still apply
the matrix to arbitrary row weights, and Keccak uses its dedicated map.

At key construction, each placement separates the fixed high bits of
its input interval from the low bits that vary. The prover computes a
shared child image on those low coordinates and adds a scaled copy at
each output offset. Different low residues, clipping and packing can
require different images of the same definition. The compiler records these
operations in dependency order. Empty gaps occupy no intermediate slots.

In the self-recursive case, 16 fresh points and one shared inherited
point previously required 17 separate input vectors of 2,827,830 field
elements each. A diagnostic build counted 218,099 image slots and
15,214 coefficient slots per forward product, about 3.6 MiB together
compared with 43.1 MiB for an explicit input vector. Both product paths
write the same 80,075 live rows. The transpose still needs to produce
all 2,827,830 live columns.

Caching every reusable transpose image took 5,338,573 slots in an
initial trial. Many placements just moved wide column ranges without
combining them. The current policy streams these contributions into
disjoint output blocks in parallel. It keeps shared single-row images,
which can be evaluated at key time, and multi-row sums whose children
span more than twice the parent width in total. The latter estimates
when computing an image once and copying it twice saves work for two
uses. This reduced the diagnostic count to 347,875 transpose slots.
These are local plan counts. Whole-process memory also includes the
key, witness, commitment and opening workspaces.

### Choosing equality tables

Each direction tries chunk widths from 1 to 16 bits, stopping at the
axis width. It splits only the fixed intervals requested by placements
and reuses tables and partial products. For a table of k bits the score
charges 2ᵏ − 1 multiplications, plus one per distinct product joining
chunks. Ties favor fewer slots. This estimates ordinary equality work.
The extra component weights in fresh claims and memory latency can
change the actual cost.

| Folded key | Forward width | Transpose width |
|:--|--:|--:|
| XMSS in the fixed topology | 5 | 7 |
| Self-recursive program | 9 | 10 |

The planner sees only prefix queries. It uses no circuit-specific settings.
Its decisions are local to the prover and leave the key digest and proof
format unchanged. The scalar verifier's table width is independent.

To repeat the comparison, use the [benchmark setup](#reproduction) with
`RECURSION_STATS=1` and five timed trials per process. Compare the projected products
in [src/verifier/vspark/products.rs:239-257](https://github.com/morgana-gpt/zoltraak/blob/766e60439ac00cae87206b78883bf740d38744e4/src/verifier/vspark/products.rs#L239-L257) with the new forward and transpose calls in [src/verifier/prover/fold.rs:26-44](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/prover/fold.rs#L26-L44)
and [src/verifier/prover/fold.rs:72-84](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/prover/fold.rs#L72-L84). See [src/verifier/vspark/dag.rs:319-351](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/vspark/dag.rs#L319-L351) for the placement rule, [src/verifier/vspark/dag/prefix.rs:68-82](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/verifier/vspark/dag/prefix.rs#L68-L82)
for the score and [examples/common/fold.rs:5-31](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/examples/common/fold.rs#L5-L31) for the isolated timer.
Tests check both directions against explicit sparse multiplication in
[tests/sparse.rs:412-459](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/tests/sparse.rs#L412-L459) and byte-for-byte fold proof identity in [tests/sparse.rs:354-364](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/tests/sparse.rs#L354-L364).

## Scoping the Boolean multiplier in the count component

A local experiment replaced the per-bit field products in
[src/programs/aggregate/common.rs:90-109](https://github.com/morgana-gpt/zoltraak/blob/ecb5e01d44afbb9529569e5bae1dedd040248724/src/programs/aggregate/common.rs#L90-L109)
with two unsigned Boolean multipliers, one for each permutation side.
Both versions below used this experimental arithmetic. The prototype
is unpublished. The [current count check](recursion-components.md#changes-to-the-recursive-programs)
keeps per-bit field products and uses narrower results.

The prototype adapted the equal-width multiplier in
[src/dsl/build/helpers/multiply.rs:28-47](https://github.com/morgana-gpt/zoltraak/blob/ecb5e01d44afbb9529569e5bae1dedd040248724/src/dsl/build/helpers/multiply.rs#L28-L47)
to a 25-bit count and a 10-bit (self) or 6-bit (fixed) slot count.
The scoped version put the product, partial rows, intermediate states
and carry checks in one scope per multiplication. The addition into
each running total stayed outside. See
[dsl-macros/src/lib.rs:81-101](https://github.com/morgana-gpt/zoltraak/blob/ecb5e01d44afbb9529569e5bae1dedd040248724/dsl-macros/src/lib.rs#L81-L101)
for how a helper invocation groups allocations.

| Topology | Multiplier | Count V-SPARK ops | Program V-SPARK ops | Root ms | Paired ms |
|:--|:--|--:|--:|--:|--:|
| Self | Unscoped | 3,915 | 94,767 | 589.5 | 980.0 |
| Self | Scoped | 3,568 | 94,418 | 587.4 | 982.3 |
| Fixed | Unscoped | 2,407 | 76,709 | 490.4 | 875.1 |
| Fixed | Scoped | 2,267 | 76,568 | 490.0 | 869.2 |

The count component shrank by 8.9% and 5.8% respectively in V-SPARK
operations. The full descriptions shrank by 0.37% and 0.18%. All
component witness widths, I/O widths and target counts stayed the same.
The self-recursive count component used 1,732 witness bits and 1,549
Boolean targets. Fixed used 1,268 bits and 1,141 Boolean targets. Both
used zero field targets.

All 30 timed pairs verified on the [matched workload](#reproduction).
Each process used 24 workers, one warmup and five measured pairs. Self
ran unscoped, scoped, scoped, unscoped. Fixed ran scoped, then unscoped.
The paired column takes the median of individual leaf and root sums.
There was no clear timing gain. The self-recursive verifying key changed
with the layout. The resulting Merkle paths required 21 more hashes
in the scoped run, even with the same signed messages.

## V-SPARK description size

The self-recursive key uses **91,713 V-SPARK operations**, down 65.8%
from 268,337. The fixed root went from 153,992 to 75,058. A smaller
description alone had little effect on the previous fold prover.

### Why scopes increased the XMSS count

The comparison varies the scopes on WOTS groups and absorption blocks.
The two-level Merkle loop stays scoped. Each WOTS group call occupies 1,339 bits
including its tag, arguments and results. Consecutive calls therefore start
at different bit offsets within a 64-bit word. A scope groups witness
allocations and also splits the output at the exact tuple boundary.
The resulting submatrices need matching dimensions and relative offsets
to share a definition. Repetition in the source alone cannot guarantee that.

| Additional scopes | Binary coordinates | Placements | Total operations | Point products |
|:--|--:|--:|--:|--:|
| None | 2,900 | 934 | 3,835 | 5,314 |
| WOTS | 3,141 | 1,119 | 4,261 | 5,380 |
| Absorption | 2,940 | 1,064 | 4,005 | 5,276 |
| Both | 3,165 | 1,038 | 4,204 | 4,962 |

Each dictionary also contains one basis multiplier. Point products
exclude equality table construction. With both scopes the entry
component’s outgoing call map grew from 1,917 to 2,342 operations.
Inlining single-use scope nodes in a diagnostic build saved only 73 of
the 369 extra operations.
The scoped program needs fewer products in the prepared point evaluator
and has the same projected fold work. Both scopes remain in place.

### What reduced the recursive programs

1. Split equality tables from the most significant coordinate down,
   emitting each pair of children in increasing index order. A whole
   interval below a prefix sums to the parent. The 94 count flags in
   the self-recursive child header previously used 4,900 affine terms
   in total, up to 64 for one flag. Now they use 365, at most seven
   per flag. Applying a flag to several constant tuple fields amplified
   the earlier cost. The header fell from 111,549 to 8,737 operations.
2. For each comparison n > 2ⁱ, share the ORs of the lower and higher bits.
   Any higher bit suffices. If bit i is set, at least one lower bit must
   also be set to make the comparison strict. De Morgan's law keeps each
   OR affine in one AND result. The self-recursive program now uses
   1,951 fewer Boolean targets and 1,845 fewer witness bits in the sum
   of static component sizes.
3. Group powers in field multiplications into six-bit windows. Different
   constants can reuse the same partial sum. The recursive builder inlines
   single-use partial sums and keeps complete multipliers. Flat and scoped
   construction still emit the original decomposition. Six gave the
   smallest dictionary in a pilot sweep of widths three through eight.

In that build the largest self-recursive component was the wide base
batch of WHIR with 14,961 operations. The [current component report](recursion-components.md#changes-to-the-recursive-programs)
shows how normalizing each query coordinate reduced that count. Several
WHIR components share definitions, so summing their operation counts
would overstate their cost to the key.

### Effect on folding and proof time

Before the DAG product change, key construction compiled the graph
into forward and transpose products for folding. Many descriptions give
the same packed word operations. The comparison below counts the shared definitions
once in the dictionary and the live entries separately in the product
plan. The size estimate uses in-memory static declarations on this
64-bit target. Proof lengths and the key hash input have different layouts.

| Self-recursion | Previous | Combined |
|:--|--:|--:|
| Binary coordinates | 195,557 | 37,664 |
| Basis multipliers | 64 | 64 |
| Placements | 72,716 | 53,985 |
| Estimated static dictionary bytes | 2,600,258 | 1,839,648 |
| Point evaluator products excluding tables | 163,271 | 142,954 |
| Fresh evaluator products excluding tables | 181,351 | 161,460 |
| Live rows | 81,530 | 80,075 |
| Live columns | 2,829,675 | 2,827,830 |
| Unit copies | 406,790 | 332,197 |
| Weighted entries | 3,335,232 | 3,317,565 |
| Packed spans | 40,198 | 40,293 |

The selector changes reduce the number of distinct coefficients and the
work of the point evaluator. Sharing partial multipliers further shrinks
the dictionary. The fold still processes almost all the same columns
and weighted entries. The isolated measurements reflect this.

| Root | Program | V-SPARK ops | Leaf ms | Root ms | Paired ms | Paired A / B ms | Fold A / B ms | Root verify ms |
|:--|:--|--:|--:|--:|--:|--:|--:|--:|
| Self | Previous | 268,337 | 390.8 | 642.2 | 1,032.8 | 1,036.2 / 1,030.1 | 82.06 / 83.35 | 55.5 |
| Self | Selectors only | 110,559 | 394.5 | 632.4 | 1,026.9 | 1,035.0 / 1,023.0 | 82.58 / 82.48 | 50.6 |
| Self | Selectors and sharing | 91,713 | 391.6 | 633.0 | 1,025.5 | 1,025.2 / 1,026.4 | 82.10 / 81.67 | 50.5 |
| Fixed | Previous | 153,992 | 389.1 | 496.8 | 883.7 | 888.1 / 880.5 | 5.92 / 5.89 | 42.9 |
| Fixed | Selectors and sharing | 75,058 | 379.9 | 487.5 | 867.8 | 865.9 / 868.6 | 5.91 / 5.89 | 41.8 |

The self-recursive paired median improved by 0.7%. The two blocks show
little evidence for a separate timing benefit from sharing multipliers.
Fixed-root timings also include a faster leaf in this sample, even though
the standalone XMSS description and proof were unchanged. Treat the
timings as observations on this server.

The key digest binds the dictionary and changed with these graphs.
The new self-recursive leaf and root proofs were 215,145 and 270,817 bytes,
respectively, compared with 214,281 and 270,977 bytes before. For the
fixed topology the leaf stayed at 210,233 bytes and the root grew from
307,057 to 308,049. The fixed root and all leaves stayed at log 24.
The self-recursive root stayed at log 25.

Use the [benchmark setup](#reproduction) with 24 workers, five trials
per process and `RECURSION_STATS=1`. Block A ran the three self-recursion
versions first, then both fixed versions, in table order. Block B reversed
all five runs. Each paired time is the median of ten individual sums.
Each fold number is the median of nine replays on the verified warmup
children. Verification and replays are outside the paired timer.
All 50 measured pairs verified on the same ordered 20,800 signatures.
The leaf and root rates were 1/4 and 1/2, respectively.

To repeat the timing comparison, build the revisions linked for the
previous program in [src/programs/aggregate/field.rs:376-394](https://github.com/morgana-gpt/zoltraak/blob/883cd7aa83a04e5e716a5e0bca815299434d117e/src/programs/aggregate/field.rs#L376-L394),
selectors alone in [src/programs/aggregate/field.rs:376-422](https://github.com/morgana-gpt/zoltraak/blob/5dc1dcc2d92c5101dd20428c0276eb1dfa3363b4/src/programs/aggregate/field.rs#L376-L422),
and both changes in [src/dsl/build/vspark/subdivide.rs:7-40](https://github.com/morgana-gpt/zoltraak/blob/0f48c38da0aec69c5f3cf71ead87305557106c7c/src/dsl/build/vspark/subdivide.rs#L7-L40).
The count flags are used in [src/programs/aggregate/header.rs:169-182](https://github.com/morgana-gpt/zoltraak/blob/0f48c38da0aec69c5f3cf71ead87305557106c7c/src/programs/aggregate/header.rs#L169-L182).
That fold used the products compiled in [src/verifier/vspark/products.rs:146-237](https://github.com/morgana-gpt/zoltraak/blob/0f48c38da0aec69c5f3cf71ead87305557106c7c/src/verifier/vspark/products.rs#L146-L237).

To reproduce the XMSS scope comparison, vary the scope attributes on
[examples/xmss/program/src/lib.rs:90-102](https://github.com/morgana-gpt/zoltraak/blob/0f48c38da0aec69c5f3cf71ead87305557106c7c/examples/xmss/program/src/lib.rs#L90-L102)
and [examples/xmss/program/src/lib.rs:245-249](https://github.com/morgana-gpt/zoltraak/blob/0f48c38da0aec69c5f3cf71ead87305557106c7c/examples/xmss/program/src/lib.rs#L245-L249).
Regenerate the XMSS witness crates for each combination.
The split is visible in [src/dsl/build/vspark/hierarchy.rs:118-141](https://github.com/morgana-gpt/zoltraak/blob/0f48c38da0aec69c5f3cf71ead87305557106c7c/src/dsl/build/vspark/hierarchy.rs#L118-L141).
The pilot switches and detailed product counters were local diagnostics.
The published benchmark runners report program sizes, proof times and
the isolated fold.

## XMSS loop unrolling

Use **two Merkle levels per call**. The 32-level path now takes 15 calls
to the loop body and one final call that checks the height and root.
Keep the eight WOTS groups and eight Keccak absorption blocks together
in the entry component. These choices are explicit in the program.
Each step has a separate V-SPARK scope.

### How much to unroll

The 8∶1 heuristic divides fresh witness bits in a chunk by the live
context passed across one boundary. Exclude context inputs, call tags,
alignment and loop dispatch from the numerator. The component report
measures the complete layouts separately.

| Work per chunk | Fresh bits | Context bits | Ratio |
|:--|--:|--:|--:|
| One Merkle level | 1,861 | 422 | 4.41 |
| Two Merkle levels | 3,722 | 422 | 8.82 |
| Four Merkle levels | 7,444 | 422 | 17.64 |
| Four WOTS groups and four absorption blocks | 10,556 | 1,960 | 5.39 |
| All eight groups and blocks | 21,112 | 1,960 for comparison | 10.77 |

One level adds a 128-bit sibling, 128 swap bits, a 1,600-bit Keccak
output and five carry bits. Calling Keccak directly removes one short-hash
call for each level. The root, current node and public parameter occupy
128 bits each, the position 32 and the height six. The 128-bit header
brings an encoded call to 550 bits, or 1,100 across sender and receiver.
With that accounting two levels give 6.77 per sent bit or 3.38 per bit
across both ends. The loop and its exit accept identical arguments,
so only the target ID changes. In a pilot, an exit taking just the two
hashes raised the Boolean target count from 5,160 to 7,720 per signature.

A WOTS group returns 1,024 endpoint bits and eight checksum bits.
The checksum addition costs seven carries. A Keccak block adds 1,600
bits. Four groups plus the four prefix words fill four 17-word blocks
exactly. Splitting there would send the Keccak state, root, public
parameter, index, eight-bit checksum and 64 remaining digit bits.
A verified four-plus-four prototype added 4,176 I/O bits per signature,
one 1,960-bit payload and a 128-bit header at each end.
Keeping all eight together eliminates that transfer.

The smaller prototype also exposed a fixed-root verifier bug. The native
gate check needed ten row coordinates. Keccak still sampled eleven.
The recursive verifier now consumes only the native prefix for the gate
check while retaining every Keccak challenge.

### Measured effect

| Standalone XMSS | Previous | Two levels | Four levels |
|:--|--:|--:|--:|
| Direct calls from the entry component | 49 | 18 | 18 |
| Component executions per signature | 297 | 249 | 241 |
| Keccak calls per signature | 100 | 100 | 100 |
| Witness bits per signature | 778,487 | 747,519 | 744,087 |
| Combined I/O bits per signature | 958,128 | 883,178 | 874,378 |
| Boolean targets per signature | 4,808 | 5,160 | 5,112 |
| V-SPARK operations per program | 5,297 | 4,204 | 4,487 |

The per-signature rows weight component sizes by the first leaf's
execution counts and divide by 1,300. See the [XMSS component report](recursion-components.md#xmss).
The two-level program cuts witness bits by 4.0% and I/O by 7.8%.
The Boolean target count increases by 7.3% because the loop now has
to check the height and dispatch.

The [scope comparison](#why-scopes-increased-the-xmss-count) isolates the extra operations. A two-level pilot with scopes
only on Merkle steps needed 3,835 V-SPARK operations. Giving each WOTS
group and absorption block a scope raised that to 4,204, with identical
witness, I/O and target counts. Those scopes make the iteration boundaries
explicit but cost 369 operations in this construction.

| Root | Program | Leaf ms | Root ms | Paired ms | Block A / B paired ms | Leaf / root proof bytes |
|:--|:--|--:|--:|--:|--:|--:|
| Fixed | Previous | 387.6 | 494.9 | 883.7 | 891.2 / 879.6 | 211,481 / 306,897 |
| Fixed | Two levels | 383.9 | 495.0 | 883.4 | 876.0 / 888.6 | 210,233 / 307,057 |
| Fixed | Four levels | 382.3 | 492.8 | 876.4 | 883.3 / 874.5 | 208,209 / 308,529 |
| Self | Previous | 390.5 | 636.8 | 1,027.3 | 1,029.4 / 1,025.2 | 214,505 / 269,985 |
| Self | Two levels | 392.2 | 631.0 | 1,023.1 | 1,023.0 / 1,023.1 | 214,281 / 270,977 |
| Self | Four levels | 393.0 | 634.2 | 1,028.6 | 1,025.9 / 1,030.9 | 214,729 / 271,521 |

Each time is the median of ten verified trials in two blocks of five.
The paired time takes the median of the ten individual sums.
The fixed-root ranking reversed between blocks. Four levels saved
another 8,800 I/O bits per signature but enlarged the V-SPARK dictionary
and showed no consistent timing advantage. Two is the smallest unroll
factor that satisfies the payload heuristic. All leaves stayed at log 24,
fixed roots at log 24 and self-recursive roots at log 25.

### Repeating the loop comparison

Use the [benchmark setup](#reproduction) below with 24 workers, five trials
per process and `RECURSION_STATS=1`. In block A run previous, two and
four levels in that order, fixed then self for each. Reverse all six runs
in block B. The payload is the same 16 × 1,300 signatures throughout.
Each trial times one fresh leaf and a root using 15 staged siblings.
Changing the program changes transcript challenges and can affect root
proof sizes and call counts.

The previous entry component is in [examples/xmss/program/src/lib.rs:62-93](https://github.com/morgana-gpt/zoltraak/blob/c286c89ca7cf051f5bab3024a174c04bd4c24442/examples/xmss/program/src/lib.rs#L62-L93).
For the two-level version see [examples/xmss/program/src/lib.rs:62-102](https://github.com/morgana-gpt/zoltraak/blob/2a285cdb45543177d748f343806c0122c3d05055/examples/xmss/program/src/lib.rs#L62-L102),
[examples/xmss/program/src/lib.rs:221-249](https://github.com/morgana-gpt/zoltraak/blob/2a285cdb45543177d748f343806c0122c3d05055/examples/xmss/program/src/lib.rs#L221-L249), and [examples/xmss/program/src/lib.rs:150-206](https://github.com/morgana-gpt/zoltraak/blob/2a285cdb45543177d748f343806c0122c3d05055/examples/xmss/program/src/lib.rs#L150-L206).
For the four-level comparison set `PATH_CHUNK` to four and regenerate
both applications before building. The split, short-exit and scope
pilots were exploratory builds. Only the selected program is maintained.
The gate schedule change is in [src/programs/aggregate/gate.rs:266-285](https://github.com/morgana-gpt/zoltraak/blob/2a285cdb45543177d748f343806c0122c3d05055/src/programs/aggregate/gate.rs#L266-L285).

## Verifying key identity

The following measurements used the earlier XMSS program.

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
For the historical comparison before the identity change, the 24-core runs
used seven trials and the 10-core runs used five after one warmup. See [examples/xmss/examples/root.rs:46-129](https://github.com/morgana-gpt/zoltraak/blob/fc7dc2ca7c2f43bd90067edabed93fe4b44e254e/examples/xmss/examples/root.rs#L46-L129)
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

To print the fold breakdown and [component reports](recursion-components.md),
rerun each binary with `RECURSION_STATS=1` and one measured trial.
Each runner reports static sizes once per key and call counts for the
verified warmup leaf and root. The fold replay runs outside the timer.
