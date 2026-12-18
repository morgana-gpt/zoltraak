# Isolated quadratic arithmetic: old RCS versus word chiplets

The matched quadratic kernels are close in this experiment. At 1,048,576 word
instances, the old and word paths take about 38–39 ms for Rs64 message creation,
field folding and the remaining cubic sumcheck. This does not establish a large
quadratic speedup for chiplets. The entire arithmetic wrapper is slower on the
word path in this implementation.

All numbers below are milliseconds, with medians over four measured salts after
one warmup. Both paths use the same pinned GF(2^128) implementation and Rs64
parameters, `RUSTFLAGS='-C target-cpu=native'`, four native workers, four Rayon
workers and the System allocator on an AMD EPYC 7443P. Mode and relation order
alternate between salts. The source records have matching Keccak-256 hashes for
each pair. Raw samples, ranges, data/proof hashes and controls are retained in
the [evidence JSON](../benchmarks/word-chiplets/results/local-quadratic-native-v1.json).

| Relation | Old RCS: matched kernels | Word chiplet: matched kernels | Old arithmetic wrapper | Word arithmetic wrapper |
| --- | ---: | ---: | ---: | ---: |
| AND, 64 rows/products | 38.90 | 38.14 | 39.04 | 43.98 |
| ADD, 65 old rows / 64 new products + linear boundary | 38.69 | 37.42 | 38.85 | 43.19 |

“Matched kernels” is the per-sample sum of three **disjoint** spans: the production
Rs64 message, field fold, and all remaining cubic rounds. Cubic message
serialization, challenges and grinding are included in the cubic span. The
wrapper also includes its Rs64 setup, interpolation, other transcript work and
allocation. It is reported separately rather than silently omitted. Medians of
the per-sample sums need not equal the sum of stage medians.

| Kernel | AND old | AND word | ADD old | ADD word |
| --- | ---: | ---: | ---: | ---: |
| Rs64 message | 16.45 | 16.52 | 16.66 | 16.19 |
| Field fold | 3.92 | 11.83 | 3.83 | 11.57 |
| Remaining cubic sumcheck | 18.46 | 9.92 | 18.09 | 9.63 |

The word cubic implementation saves time here, while its current field-fold
implementation takes more. These differences nearly cancel. The word wrapper
has another 5.7–5.8 ms outside these three kernel spans; the old wrapper has
about 0.1–0.2 ms. This experiment does not separately time each operation inside
that remainder, so it does not assign that entire difference to one cause.

## Exact comparison boundary

The old side is a feature-only conditional local proof which calls the existing
production Rs64 message/fold and `Cubic` kernels. It retains every high and row
round, the ABC terminal check and all six low-coordinate normalization rounds.
The [prover and transcript reader](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/axis_bench/quadratic.rs#L119-L294)
use Fiat–Shamir challenges and the production grinding rules. This is different
from the pre-existing fixed-challenge `axis_bench::run` kernel experiment.

The word side calls the unmodified production
[AND](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/word_chiplets/and64.rs#L152-L230)
and [ADD](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/word_chiplets/add64.rs#L107-L170)
local proof APIs. ADD checks its derived carry shifts against the original five
port slice claims. No shifted word is treated as an unchecked field-linear view.

The old packing puts 64 **instances** into one word. After packing, AND has 14
instance coordinates plus 6 row coordinates; ADD has 14 plus 7. The word packing
puts the 64 **bits within a word** in the low pack and has 20 invocation
coordinates. AND therefore compares exactly 64 × 1,048,576 Boolean products on
both sides. ADD compares the actual existing old relation (one linear row plus
64 carry products) with the actual word relation (64 products plus its separate
linear boundary check).

Old ADD's 128-row logical cube does **not** double the initial ABC allocation:
the old engine stores 65 real ragged rows and introduces missing zero entries
when folding the row axis. Its initial field triples are 65 × N/64, versus N
for word ADD. The AND control shows that row padding alone does not explain
the implementation differences above.

## Preparation and complete local reductions

Input generation, input hashing, original-ABC preparation and original-port
extraction occur outside the arithmetic timer. All positive old inputs also
receive an explicit full relation scan outside that timer; its cost is shown
separately.

| Preparation | AND | ADD |
| --- | ---: | ---: |
| Old transpose | 8.53 | 8.16 |
| Old ABC affine evaluation | 1.58 | 1.94 |
| Old explicit relation scan | 1.09 | 1.05 |
| Word source-port extraction | 8.55 | 13.22 |
| Word ADD's internal packed affine transform | — | 3.07 |

The last row is **inside** word ADD's complete local timer but outside its
arithmetic span. It must not be charged to the quadratic kernel comparison.

| Complete local stage | AND old | AND word | ADD old | ADD word |
| --- | ---: | ---: | ---: | ---: |
| Complete conditional local prover | 43.87 | 49.76 | 43.72 | 54.60 |
| Original-slice normalization | 4.87 | 5.03 | 4.86 | 6.95 |
| Transcript verification, excluding endpoint oracle | 0.104 | 0.416 | 0.104 | 0.479 |
| Known-data endpoint oracle, outside proving timer | 4.60 | 22.51 | 4.66 | 37.74 |

The complete local endpoints differ. The old proof ends at an ordinary
original-ABC **bit** claim after six low-coordinate rounds. The word proof ends
at original-port **word** functionals after raw-slice normalization and its
local Phi/grind. The table preserves those costs and does not interpret their
ratio as pure quadratic performance.

## Verification and scope

Each emitted sample is read by its actual local transcript verifier and its
terminal claim is checked against the known original arrays, outside the
proving timer. The driver keeps these
[checks separate](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/benchmarks/word-chiplets/quadratic_compare.rs#L291-L337).
There is no commitment, matrix transport or PCS in this benchmark. The old
common layer's native/bus/Keccak branches are absent; this isolates its Boolean
branch, not its complete common-layer prover. No production key, proof format
or protocol was changed.

The native smoke and million-instance run produced 40 accepted sample proofs
and eight additional positive control proofs. Each run passed the same 26
distinct rejecting controls: six actual emitted false proofs, sixteen malformed
or wrong-context streams, and four changed-original-endpoint cases. Two separate
invalid-relation scan controls also rejected. The actual false proofs include
wrong results with matching endpoint data and wrong ADD carry/residual ports.

An initial build lacked the accepted native CPU flag and selected portable
F128 arithmetic. Its timing results are excluded. It was fully reaped before
the corrected run; the final runner validates actual Cargo flags before
allowing measurements. All 40 corresponding local proof streams are identical
between those implementations, providing an additional arithmetic-parity check.

Compiled source is `74f7da4fa67f2c29d69c0b5fbdc71f8851c16675`. The frozen
92-library manifest is at
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/local-quadratic-native-v1/runtime-manifest.json`,
SHA-256 `4d7f71b9fb2035344197305733ee04afc4c573f77234a569993b90ccb01677ac`.
The [runner](../benchmarks/word-chiplets/run_quadratic_compare.py) documents the
exact native Cargo command, freezes actual artifacts and runs smoke before the
million-instance matrix. This is a small isolated comparison, not an end-to-end
prover or transaction throughput claim.
