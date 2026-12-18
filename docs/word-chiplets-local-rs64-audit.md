# Old and word-chiplet RS64: axes and local materialization

The matched old Rs64 backend already uses the same packed first-message and folding kernels as the word Boolean chiplets. Its special Boolean response before field materialization belongs to the Ordinary backend, which was not selected in the old/new addition comparison. The word path does materialize a larger cubic table and has extra normalization/map work, but existing timings do not support attributing the whole remaining gap to its cubic table or axis order.

This audit concerns published runtime `ca7f61532c73a9b829cf632693a5244de7cb42f1` and the unchanged local arithmetic inherited from the frozen `829fda7` comparison. It adds no runtime change, axis change, protocol mode or formal proof. The planned wider mixed-layout comparison remains paused.

## What the packed coordinates mean

Let j denote an addition invocation, b a bit position within a word, g a Boolean constraint row, and c a source component. A word in the shared RS64 kernel always contains 64 Boolean values. The two adapters choose different Boolean axes for those values:

| Stage | Old Rs64 addition | Word Add64/And64 |
|---|---|---|
| One packed u64 | One constraint operand for invocations 64q through 64q+63 | One operand's bit positions 0 through 63 for invocation j |
| Polynomial interpolation axis | Low six invocation coordinates | Six bit-position coordinates inside a word |
| Coordinates after RS folding | Remaining invocation coordinates, component, constraint row | Word-invocation coordinates |
| Cubic challenge order | High invocation, component, constraint row | Invocation index, low coordinate first |
| Final normalization | Six deferred low-invocation rounds | Direct authenticated raw bit-slice values |

The old adapter's [RS calls and Cubic construction](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/verifier/prover/layer.rs#L248-L302) show this orientation. The new adapter [passes contiguous packed words to those same kernels](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/and64.rs#L176-L218). Their different interpolation axes change the reduction, not merely the order of an already folded table in memory.

For the matched 65,536-addition old program, six invocation bits are RS packed; the cubic phase binds ten high invocation bits, one component bit, and seven constraint-row bits: 18 rounds. The six low-invocation normalization rounds follow. New Add has 16 cubic rounds over invocations and sends five sets of 64 raw bit-slice claims instead of a six-round bit tail. The old program has 65 constraint rows, including its linear initial-carry row. On a valid nonoverflowing witness that row is all zero and is omitted from its RS operand list; its public row coordinate and the 128-row cube still exist.

The fixed 128 pack weights also sit on different coordinates: old on the lowest seven remaining invocation-pack bits; new on the lowest seven invocation bits after packing the bit positions. Both are using the Boolean RS kernel. FieldMul64 is different: it packs 64 full K-valued word invocations, uses random extension-field weights rather than the Boolean-only fixed 128 weights, runs high invocation rounds, and normalizes six low word coordinates. It should not be compared with Boolean packing by treating one K multiplication as 64 independent bit conjunctions.

## First responses and later folds

Old Rs64 constructs ordinary field-valued `Cubic::new` rows immediately after RS folding. Its messages [assemble a worker-local weight/ABC scratch row](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/verifier/prover/cubic.rs#L150-L179) and call the shared field cubic kernel. The original packed-Boolean first-response specialization is reached through [ordinary_boolean and Cubic::from_boolean_rows](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/verifier/prover/layer.rs#L76-L110). It is not used by the Rs64 profile in the matched comparison.

New Add first [builds three transformed u64 arrays](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/add64.rs#L134-L152): B XOR Sum, A XOR Sum, and a neighboring-carry expression. Old computes the corresponding Boolean affine operands into packed channel arrays before the local RS phase. Neither of these stages creates one field element per original Boolean bit; both retain packed u64 Boolean data until their RS fold.

After RS folding, new And/Add creates a complete padded table of four F128 values per invocation: weight, A, B and C. Old retains three F128 operands per active row/pack and keeps its weight axes factored. Both later use the exact same `local_round_part` cubic arithmetic. Their representation/scheduling differs:

| Selected payload at 65,536 valid additions | Old | Word Add |
|---|---:|---:|
| Packed affine/transformed ABC words | About 1.52 MiB across 65 channel rows | 1.50 MiB across three transformed arrays |
| Folded F128 ABC payload | 3 MiB across active gate rows | 3 MiB temporary |
| Persistent four-field cubic table | None | 4 MiB |
| Cubic message scratch | About 64 KiB per worker initially | Uses the persistent table |
| Initial instance/pack weight table | 16 KiB, plus small row/component weights | One weight per record inside the 4 MiB table |

These are source-derived payloads, not measured peak process memory. In particular, the new 3 MiB folded payload remains live while the 4 MiB table is built, then is dropped. Old worker scratch is reused between gate rows within one message and regenerated for the next round. Other primary/image/channel buffers remain outside this table accounting.

Old folds each owned ABC row in place and truncates its live prefix. New also folds in place; it does not allocate another full-sized table each round. It does, however, [compact chunk prefixes after parallel binds](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/and64.rs#L264-L308). At this size those compactions move approximately 3.25 MiB in total, beyond the fold writes. Old row-local prefix folding avoids that global compaction. This is a concrete traffic difference, not a measured time attribution.

FieldMul64's current high-round implementation separately allocates replacement half-sized field vectors when binding. Its high table has only N/64 records, so at N = 65,536 its four initial field vectors total 64 KiB, not the Boolean chiplet's 4 MiB. That is a distinct potential implementation issue with a much smaller footprint at this size.

## What the existing complete-proof trace establishes

The [paired trace](https://github.com/morgana-gpt/zoltraak/blob/93b292dc1e2758c1573cd5aa6b42ffd3fb38a50c/benchmarks/word-chiplets/results/2026-12-18-old-new-add/paired-trace/README.md#L5-L22) used unchanged complete proofs. Its detailed child spans show:

| Local stage | Old | Word Add |
|---|---:|---:|
| Shared RS64 first message | About 1.25–1.34 ms | About 1.23–1.30 ms |
| Shared RS64 field fold | About 0.33 ms, with one 0.52 ms sample | About 0.33 ms |
| Cubic message/bind work | About 1.44–1.56 ms | About 1.74–1.83 ms |
| Slice normalization kernels | About 0.46–0.50 ms | About 0.61–0.64 ms across five calls |
| Whole local stage | About 3.87–4.35 ms | About 6.27–6.61 ms |

Old local spans include its small native/bus/common-stage work; the new local stage also includes Add transformations, map setup, transcript work and returned-claim construction. The cubic difference alone is only a few tenths of a millisecond in this trace. These are fixed-transcript diagnostic samples, not a fresh cross-protocol benchmark, and their uninstrumented remainder still includes grinding.

The local/PCS timing boundary also differs. New Add invokes [sample_map inside its local prover](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/add64.rs#L154-L162), and [sample_map performs a 13-bit grind before constructing Phi](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/bit_bridge.rs#L321-L330). Old defers its Phi and claim-batching challenge to the [mixed PCS opening, under one grind](https://github.com/morgana-gpt/leanVM/blob/fcb474d481facee5baa19e6dba99dd872db66db5/crates/experimental_prover/pcs/src/stack_open.rs#L271-L279). The factored word mode retains its local Phi grind and later performs [a separate fresh OOD-batching grind](https://github.com/morgana-gpt/leanVM/blob/fcb474d481facee5baa19e6dba99dd872db66db5/crates/experimental_prover/pcs/src/stack_open.rs#L158-L163). Moving a cost between local and PCS spans is not a protocol-wide saving; nonce-search luck can affect the fixed-transcript remainder. No claim here assigns that remainder definitively to grinding.

## Isolated additive-map and claim construction

A separate bounded driver times the existing public RingMap methods on the unchanged compiled candidate. Each stage has 64 varied deterministic inputs per round, with one warmup round and three measured rounds. Outgoing slice values are supported only at bit zero. This original synthetic sample zeroed the entire initial-residual carrier; that is not the canonical full a XOR b XOR sum carrier, whose low bit alone is zero. Actual complete canonical proof fixtures were unaffected. These serial portable-arithmetic kernels use System allocation; four native and four Rayon workers are configured, but this isolated arithmetic dispatches no parallel jobs. There is no transcript, commitment, grinding or complete-proof claim in these microbenchmarks.

| Operation | Median time per call |
|---|---:|
| RingMap::from_challenges | 0.2233 ms |
| Combine five raw port-slice arrays | 0.0167 ms |
| RingMap target on 64 slices | 0.0613 ms |
| Construct five word functionals | 0.0223 ms |
| Add claim block, excluding map construction | 0.1026 ms |

The last row composes the exact Add claim operations from their public helpers; it contains combination, target and five functionals, so it must not be added to those three separate rows. Map construction includes 128 coordinate-map evaluations for its nibble table, about 2,048 E multiplications and 9,216 E squares, plus coefficient setup. Each functionally identical returned port also clones the fixed map table. Despite these operation counts, measured map setup plus claim construction totals only about 0.326 ms here. This constant does not explain the whole local-stage remainder.

Raw [samples](../benchmarks/word-chiplets/results/2026-12-18-local-rs64/samples.json), [summary](../benchmarks/word-chiplets/results/2026-12-18-local-rs64/summary.json) and [exact frozen linkage/commands](../benchmarks/word-chiplets/results/2026-12-18-local-rs64/manifest.json) are retained. No optimization or axis change followed this measurement. The next useful diagnostic is attribution of the remaining unspanned local work, including actual transcript/grinding and initial four-field table construction; a map-only optimization cannot be justified as a complete explanation of the gap.

A corrected carrier sample and the warmed 1,048,576-addition/full-stage diagnostic are retained in [the follow-up report](../benchmarks/word-chiplets/results/2026-12-18-homogeneous-profile/README.md). The corrected map-only result is 0.2217 ms for map construction and 0.1021 ms for the claim block excluding the map; it remains a synthetic arithmetic microbenchmark, with transcript and grinding excluded.
