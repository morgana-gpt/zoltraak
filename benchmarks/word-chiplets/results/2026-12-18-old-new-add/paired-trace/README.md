# Paired old/new stage diagnostic and padding geometry

The new backend performs substantial extra dense weight construction and primary-word reduction. The original large-batch regression is not explained by a larger commitment domain or substantial secondary-image zero padding. These observations identify concrete additional work; they do not establish a causal explanation for every millisecond of the original comparison.

The original [comparison](../README.md) remains 39.59 ms old versus 54.93 ms word for 65,536 additions. This separate diagnostic attaches a minimal tracing Subscriber to the same frozen runtime, source `829fda7e31cf7ec08c0e99d3152fb747b1ce71c3`, with the same inputs, salt 1, security parameters, System allocator and four native/four Rayon workers. Backend order alternates. All eight complete proofs, including two warmups, verify and are byte-identical to the original retained salt-one proofs. No runtime or protocol change was made.

The following are three diagnostic samples, excluding warmup, in milliseconds. They repeat fixed Fiat–Shamir streams and include tracing overhead. They are not new comparison medians. A dash denotes a stage without a directly corresponding span; rows are not necessarily one-to-one algorithms.

| Stage | Old 1 | Old 2 | Old 3 | Word 1 | Word 2 | Word 3 |
|---|---:|---:|---:|---:|---:|---:|
| Complete outer prover | 35.284 | 32.021 | 34.632 | 62.371 | 58.312 | 62.052 |
| Commitment | 3.850 | 2.940 | 3.714 | 5.184 | 3.256 | 5.506 |
| Local quadratic check | 4.349 | 3.874 | 4.061 | 6.575 | 6.274 | 6.608 |
| Scatter/matrix/secondary gather | 0.287 | 0.248 | 0.244 | 2.327 | 2.196 | 2.338 |
| Universal contraction | 1.002 | 0.663 | 1.058 | — | — | — |
| Initial tiling | 2.497 | 2.408 | 2.369 | — | — | — |
| Dense weights, batching and transpose | — | — | — | 9.865 | 10.040 | 10.065 |
| Closing field table preparation | — | — | — | 4.817 | 5.017 | 4.746 |
| Closing primary product sumcheck | — | — | — | 3.332 | 3.321 | 3.317 |
| PCS opening | 20.213 | 19.080 | 20.260 | 26.346 | 24.334 | 25.704 |

Old commitment is the commit span; word commitment includes OOD. The outer timer includes primary packing in both cases. Old local quadratic includes its small bus reduction; word local is Add64 and its one-receipt permutation argument is below 0.004 ms. Word outer timing also includes serialization of its small profile object in the driver. Nested spans are inclusive and must not be summed with their parents. Full observations and exclusive subtimes are in [trace.json](trace.json) and [spans.csv](spans.csv); [manifest.json](manifest.json) records the exact frozen linkage and command.

## Padding and materialization are different issues

| Geometry at 65,536 additions | Old | Word |
|---|---:|---:|
| Logical primary K64 words | 196,609 | 196,609 |
| Written commitment K64 words | 200,704 | 200,704 |
| Commitment domain K64 words | 262,144 | 262,144 |
| Log commitment domain | 18 | 18 |
| Logical Boolean carry products per addition | 64 | 64 |
| Additional initial-carry condition | 1 linear row | 1 linear bit condition |
| Live/padded chiplet image K64 words | — | 327,682 / 327,703 |
| Closing primary product domain | no equivalent dense table | 262,144 positions |
| Two closing F128 table capacities | no equivalent dense pair | 8,388,608 bytes |

The old Boolean view has six additional bit coordinates per physical word. Those coordinates do not mean that its commitment stores 64 times more words. Old local addition has 65 Boolean rows, padded to a 128-row logical domain; its packed RS64 path handles this row structure. The word addition has one 64-product chiplet plus a linear initial-carry check. Comparing those row dimensions directly to primary-word dimensions would mix different axes.

The new path builds a dense E-valued weight for each chiplet port, transposes those weights into one E-valued coefficient per primary word, then allocates two full-primary F128 tables and proves their inner product. The source explicitly shows [dense family weights and primary pullback](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/word_chiplets/protocol.rs#L397-L427) and [the two tables and closing sumcheck](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/word_chiplets/word_opening.rs#L145-L180). At this size the dense secondary weights contain 327,703 E elements, about 5 MiB, and the unpadded primary pullback contains 196,609 E elements, about 3 MiB, in addition to the measured 8 MiB closing pair. These are selected payload sizes, not measured peak process memory.

The old contraction first [projects each component's source columns over the shared instance point](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/verifier/prover/open.rs#L15-L22). It then [contracts matrices with those short projected source vectors](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/verifier/prover/open.rs#L47-L115), rather than constructing a full-primary E-valued coefficient table. Its measured contraction is mostly the active projections, 0.60–0.99 ms; the source-fold sumchecks themselves are about 0.05 ms. The subsequent initial tiling still reads/reduces the packed witness; it is not free.

Thus the extra new weight/closing work is real and measurable. The common record-axis reduction and a structured primary binding are relevant ways to retain source projections; neither has been implemented or measured by this diagnostic. The current secondary padding adds only 21 words beyond its live images.

## PCS scope and remaining uncertainty

Old sends one OOD point plus a ring-switch claim with its 64 already computed slices to [the mixed opening](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/verifier/prover/mod.rs#L95-L116). Word sends the closing primary point plus its OOD point, with an empty ring-claim list, to [the same PCS entry point](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/word_chiplets/word_opening.rs#L183-L210). Domain, rate and fold configuration agree; the claim types and resulting transcript differ.

PCS basis construction is actually cheaper in the word case: about 0.03 ms versus old 1.42 ms. The observed word PCS excess is largely inside uninstrumented exclusive work: 12.77–14.12 ms versus old 5.99–6.34 ms. This includes transcript-dependent grinding and other work outside existing child spans. Fixed salt repeats the same search work, so these samples cannot establish a general PCS slowdown caused by the claim-type change. No optimization, proof-format change or further timing run followed this trace.
