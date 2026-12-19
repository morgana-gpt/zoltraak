# Actual 30-message aggregate: old single-tiling Rs64

One fixed-key proof of all 30 actual admitted-message witnesses from historical
mainnet block 18,884,864 verifies. Median **pack + prove is 3.177 seconds** over
three measured untraced samples, after one warmup. The proof is **336,321
bytes**. Setup, witness generation, verification and artifact I/O are outside
that producer timer. This is a conditional admitted-message benchmark;
transaction admission, between-message prepayment/fees and independent native
recovery are outside the producer's acceptance statement.

All samples use one key and the same saved witnesses. The four untraced runs
and separate traced diagnostic produce identical proof/header bytes and verify.
Changing the final public unused-gas field or a public native-output limb makes
the retained proof reject; these are changed-statement controls, not newly
generated false-witness proofs.
[Producer timer and exact repeats](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/message_batch_proof.rs#L378-L445),
[negative controls](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/message_batch_proof.rs#L465-L490).

| Measured untraced stage | Median | Range, three samples |
| --- | ---: | ---: |
| Pack + prove | 3,177.169 ms | 3,164.560–3,187.771 ms |
| Pack | 91.871 ms | 91.424–92.065 ms |
| Prove after packing | 3,085.745 ms | 3,072.494–3,095.900 ms |
| Verify, separately timed | 200.660 ms | 197.779–204.466 ms |

The warmup producer took 3,650.319 ms and is excluded from the medians. Each
stage median is computed independently: median(pack) + median(prove) need
not equal median(total). Exact samples are in [primary-samples.csv](primary-samples.csv).

One-time setup in this run was: fixed-RCS compilation 8,704.680 ms; saved
witness loading/claim-count checks 1,391.257 ms; validation and typed aggregate
preparation 23,721.354 ms; borrowed Boolean-retention/geometry scan 11,385.965 ms;
key construction 19,775.918 ms. These are separately recorded setup intervals,
not part of the 3.177-second producer. The saved frames are revalidated under
the actual program; the benchmark does not measure their earlier serial WG.
[Loading and preparation](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/message_batch_proof.rs#L230-L334).

The separate diagnostic has prove-after-pack wall time 3,066.423 ms and pack
time 91.635 ms. Its nonoverlapping root spans are:

| Diagnostic root | Inclusive wall time |
| --- | ---: |
| Common quadratic layer | 1,185.498 ms |
| Commitment | 391.332 ms |
| PCS opening | 585.312 ms |
| Initial tiling | 235.828 ms |
| Mul256 reduction | 188.923 ms |
| Paired Keccak rounds | 176.384 ms |
| Universal contraction | 167.227 ms |
| Scatter and linear maps | 75.930 ms |
| OOD evaluation | 6.081 ms |

All roots sum to 3,012.515 ms, leaving 53.909 ms outside those spans. The
same diagnostic's prove-after-pack minus commitment and PCS is **2,089.779
ms**, including that residual, scatter and OOD work. The five selected IOP
roots alone sum to 1,953.860 ms and are not the entire inclusive cut. The
common layer contains Boolean, bus and Keccak-base work. Nested spans must
not be added again, and diagnostic stages must not be subtracted from primary
untraced medians. [Accounting definition](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/message_batch_metrics.rs#L183-L234).

The source has 898 components including appended native worker 897. The final
prepared bridge has 912 components: 309 active, of which 295 are source
components and 14 are entry/public adapters. It has one entry and one continuous
allocator stream **1 → 6,434**, with no intermediate allocator exposed as an
external endpoint.
[Aggregate boundary checks](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/message_batch_proof.rs#L295-L332).

| Geometry | Source 898 | Prepared 912 |
| --- | ---: | ---: |
| Component visits | 674,321 | 675,569 |
| Source words | 26,223,900 | 26,237,279 |

The prepared B is 1,679,185,856 source bits; G is 653,019,725 Boolean-row
visits. M is 7,642,073,879 precanonical matrix-entry invocations including
constants and port projections; 93,594,039 implicit Keccak receipt entries
are listed separately. These are actual shaped-workload descriptors, not a
universal time model T(B,G). There are 29,239 Keccak permutations and 7,599
wide-integer products. The packed payload has 26,968,254 words: its extra
730,975 words are exactly 25 hidden midpoint words per Keccak permutation.

Retained Boolean pack capacity is **8,853,107 packs**, containing 557,623,264
live-visit lanes and 8,975,584 padding lanes: **98.416% capacity utilization**.
There are 8,701,554 nonzero ABC packs; the remaining 151,553 packs inside
retained rows still represent work. Capacity utilization is not the fraction
of nonzero Boolean values.

| Cumulative component population | Components | Share of retained pack capacity | Share of padding lanes |
| --- | ---: | ---: | ---: |
| Visits ≤ 1 | 14 | 0.086% | 5.367% |
| Visits ≤ 4 | 31 | 0.241% | 14.667% |
| Visits ≤ 16 | 61 | 0.548% | 31.287% |
| Visits < 64 | 123 | 0.950% | 42.857% |
| Visits ≤ 64 | 124 | 0.958% | 42.857% |

These populations include helpers, providers and public adapters. Shares use
retained row-packs weighted by each component's actual row count and visits;
component count alone is not the denominator. They are capacity ratios, not
measured runtime shares or a conclusion about another tiling architecture.
[Metric definitions](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/message_batch_metrics.rs#L31-L97).

The ten largest components account for 70.979% of retained pack capacity.
The largest three are PUSH1–PUSH32 variant 1 (24.272%), code scanning's
`code_scan_direct_rest` (14.353%) and trie child-reference decoding (8.650%).
[top10.csv](top10.csv) also ranks matrix-entry and logical-packet-word work,
with each denominator kept separate. Existing row elision removes 1,536,006
nominal packs (14.785%); this differs from the zero packs inside retained rows.

The run used four workers and a 24 GiB total address-space cap. The complete
setup/prover child peaked at 5,713,324 KiB RSS; this is a process peak, not an
isolated proving-stage allocation measurement. Both compile-driver and
validate/pack/prove/verify children exited zero and were reaped. No backend
library rebuild occurred.

The exact source commit is `b77e9130eb2d89c6c896571ace1eb3913b4901aa`;
runtime manifest is `7ca9da744985fc609aee706a8e3c717ef1ea870f66705b07e05ebf6421e52eb9`.
Its RCS core source is `a2f4acc32abbbd20f17b0a5a070c1062bb5736a4`; current
validation also checks retained witnesses generated with the archived runtime.
Fixed guarded source, worker, full key digest, executable/library hashes,
commands and all output pins are in [provenance.json](provenance.json).

The HDD benchmark manifest SHA256 is
`4c22359526887880b7462da49a69d717f21bb103ba6652ebd55c6b9527847383`;
final WG manifest SHA256 is
`30fdc7264fffdaf1d4c0e130e5d4b6bc1fc690ccc83c0a3d0640ba643af91bdb`.
Proof SHA256 is
`5d0a07546b562ee76a70efe2e203f55383c40611262a59a509d34e0d6b9a30ab`.
Raw binaries, proof header, claims, native bytes and full geometry remain in
`/home/codex/work/evm-message-proof-artifacts/block-path/message-aggregate-benchmark-v1`.

[report.json](report.json), [occupancy.json](occupancy.json) and
[components.csv](components.csv) are byte-exact selected producer artifacts.
[summary.json](summary.json) and the small CSVs provide derived tables.
An independently hash-pinned reconciliation audit is recorded in provenance.
At this producer boundary, two public ECRECOVER checks remained outstanding;
`native_crypto_checked=false` and `pending_native_checks=2` preserve that
historical scope. Separate outer verification is outside this benchmark leaf.
It makes no full-block, Osaka, semantic-refinement or full-validation gas/s
claim. The source/frame/retention measurements are actual admitted-message
workload evidence rather than an every-component-once or synthetic estimate.

The [separate completed outer gate](../outer-all30-v1/README.md) now verifies
the same proof, discharges those native obligations and checks all historical
transaction/state/receipt/withdrawal links. Its checks remain outside these
producer timings and do not change the immutable producer report.
