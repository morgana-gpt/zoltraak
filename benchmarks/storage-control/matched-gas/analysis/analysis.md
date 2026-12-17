# Matched-gas component shape analysis

This is a read-only analysis of the five retained matched-gas cases. It performs no proof, key setup, source-circuit change or new timing run. `catalogue.rs` links the exact measured native library and extracts the actual 985 compiled source components plus the 13 existing message-boundary components. `analyze.py` joins that table to the retained statements, headers and report. All five weighted row/term, source-visit, source-port-word and native Keccak totals match the measured report and the independent audit's `cases.csv` exactly.

The equal-row comparison does **not** support an explanation based on more active static rows or substantial padding. The remaining difference is consistent with concentrated long row vectors, scheduling/cache behavior and additional bus/Keccak work, but these data do not establish a causal breakdown.

## Actual shape

`R` is the sum of the Boolean row counts of components with positive visit count, counting each such component once. `B = Σ R_c n_c` is the weighted number of Boolean row visits. The row-weighted mean is `B/R`. The ABC element count after three instance binds is `Σ R_c ceil(n_c/8)`; each ABC occupies 48 bytes, excluding vector metadata and allocator overhead.

| Case | Active IDs | R | B, millions | B/R | Instance bits | ABC elements after 3 binds | Bus pair instances | Header tiles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original ×512 | 120 | 79,939 | 150.066176 | 1,877.3 | 15 | 18,758,272 | 794,625 | 419 |
| 32-key SLOAD ×448 | 111 | 58,729 | 184.104256 | 3,134.8 | 17 | 23,013,032 | 1,076,097 | 1,034 |
| 32-key SSTORE ×188 | 114 | 68,978 | 149.229136 | 2,163.4 | 17 | 18,665,793 | 927,593 | 1,633 |
| 4,096-key SLOAD ×448 | 111 | 59,603 | 309.947904 | 5,200.2 | 18 | 38,743,488 | 1,881,601 | 1,036 |
| 4,096-key SSTORE ×188 | 114 | 69,852 | 254.679088 | 3,646.0 | 17 | 31,847,037 | 1,707,041 | 1,836 |

The CSV `active-components.csv` contains every active physical ID, actual name, visits, static rows/terms, weighted rows/terms, send/receive slots, port words, header tiles and post-bind vector lengths. `row-lengths.csv` groups the Boolean rows by actual visit count, and `instance-rounds.csv` records each instance round's lengths and padding separately for Boolean and bus rows.

The original versus 32-key SSTORE comparison is particularly informative:

- Weighted Boolean rows decrease 0.56%; active static rows decrease 13.71%; Boolean terms decrease 16.26%.
- ABC payload after three binds decreases from 858.69 MiB to 854.45 MiB.
- Weighted bus pair instances increase 16.73%, and source port words increase from 16.205 M to 20.087 M (23.96%). The bus is separate work, not represented by the Boolean row total.
- Native Keccak calls increase from 8,704 to 11,092 (27.44%). Its common/base span nests callbacks to the common layer; that span is not an independent additive Keccak cost.
- The instance axis grows by two bits. The implementation stores ragged rows, so the conceptual occupancy of the global instance cube is not allocated padding.

## Padding and odd lengths

The source materializes a row at length `ceil(n_c/8)` after the third bind, and computes a message with the next even scratch length. The dense bind reads a missing odd sibling as zero, writes the prefix in place and truncates. It does not append a zero, increase the ABC vector capacity or copy that vector. See [materialization](https://github.com/morgana-gpt/zoltraak/blob/5b5c024089685dec77f0997b1ee6d48bb8242184/src/verifier/prover/cubic.rs#L23-L60), [message scratch](https://github.com/morgana-gpt/zoltraak/blob/5b5c024089685dec77f0997b1ee6d48bb8242184/src/verifier/prover/cubic.rs#L128-L155) and [bind](https://github.com/morgana-gpt/zoltraak/blob/5b5c024089685dec77f0997b1ee6d48bb8242184/src/verifier/prover/cubic.rs#L239-L284). These files are unchanged in the measured harness's source commit.

There are 33,131 nontrivial odd-length rows at the first dense bind of 32-key SSTORE, versus zero in the original. That is real geometry but does not trigger the proposed ABC reallocation. SSTORE's 64-bit packed-column occupancy is 99.453%, and its eight-instance materialization occupancy is 99.9349%; original occupancies are 100%. All dense instance-round message entries, including even padding, total 38,514,706 versus 38,168,350: only 0.91% more. Including the first three packed rounds gives 299,689,996 versus 300,784,158 entries, 0.36% fewer. These are structural loop-entry counts, not measured CPU instruction counts; challenge-dependent zero-weight shortcuts are not modeled.

The 448-copy lengths do produce paths such as `56→28→14→7` where 512 copies give `64→32→16→8`. However the ordinary Cubic message and bind use scalar adjacent pairs, not an eight-wide SIMD kernel with a remainder path. The `hypothetical_*_mod_8` CSV columns are diagnostics only, not an assertion that the current common layer executes that kernel. See the actual [pair arithmetic](https://github.com/morgana-gpt/zoltraak/blob/5b5c024089685dec77f0997b1ee6d48bb8242184/src/verifier/prover/cubic.rs#L383-L397).

## Concentration and candidate mechanisms

The largest source-row contributor in all five cases is `trie_child_reference_decode`, ID 494, with 737 static rows. In the original it has 32,768 visits and accounts for 16.09% of B. In 32-key SSTORE it has 66,176 visits and accounts for 32.66% of B. In the larger SSTORE case it reaches 126,336 visits and 36.55% of B. Those rows remain contiguous in the row job order.

| Case | ID 494 row length after 3 binds | ABC bytes per row | ABC + even message scratch | Share of B |
| --- | ---: | ---: | ---: | ---: |
| Original ×512 | 4,096 | 196,608 | 458,752 | 16.09% |
| 32-key SLOAD ×448 | 9,856 | 473,088 | 1,103,872 | 31.56% |
| 32-key SSTORE ×188 | 8,272 | 397,056 | 926,464 | 32.66% |
| 4,096-key SLOAD ×448 | 18,816 | 903,168 | 2,107,392 | 35.79% |
| 4,096-key SSTORE ×188 | 15,792 | 758,016 | 1,768,704 | 36.55% |

The host is an AMD EPYC 7443P with 24 physical cores, 512 KiB L2 per core and four 32 MiB L3 regions. The row-plus-message footprint crosses 512 KiB in all storage cases while the original's 448 KiB estimate fits below it. This estimate excludes other live data and retained scratch capacity; it is a cache hypothesis, not a cache-miss measurement. Materialization alone has a smaller input/output working set and should not be conflated with this message estimate.

The row-level jobs are [enumerated in component/row order](https://github.com/morgana-gpt/zoltraak/blob/5b5c024089685dec77f0997b1ee6d48bb8242184/src/verifier/prover/layer.rs#L76-L103). Materialization dispatches one whole row per task. The dependency's [scheduler](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/parallel/src/lib.rs#L232-L260) claims contiguous ranges using remaining task count divided by four times the worker count, rather than total row length. Evaluating that formula near the child-reference region with 24 workers gives about 316 rows per claim for original and 321 for 32-key SSTORE. Thus a few long claims can hold a much larger fraction of SSTORE's work. These figures are an approximate counter model, not observed per-worker assignments; concurrent counter reads and dispatch participation vary.

This makes length-weighted or bounded-entry row jobs a narrow prover experiment worth reviewing. Materialization could divide long row construction into owned, disjoint output slices; message reduction could split long rows into adjacent-pair chunks with the same coefficients, and bind could use disjoint pair ranges. Such work must preserve the existing row indices, transcript coefficients and ordering. Nothing here implements or measures that change.

## Existing timing and resource evidence

All values below are medians of the three retained warm proofs; no additional timing was run. CPU/wall is total process user+system CPU divided by proving wall time, not a direct count of useful workers. Process-wide faults cannot assign a cause to a particular span.

| Case | Prove ms | Common ms | Materialize ms | CPU/wall | Minor faults |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original ×512 | 1,242.356 | 867.119 | 48.573 | 12.656 | 78,906 |
| 32-key SLOAD ×448 | 2,197.331 | 1,750.586 | 127.501 | 9.704 | 192,841 |
| 32-key SSTORE ×188 | 1,972.664 | 1,549.261 | 92.173 | 9.146 | 150,595 |
| 4,096-key SLOAD ×448 | 4,048.896 | 3,378.111 | 328.124 | 8.801 | 534,305 |
| 4,096-key SSTORE ×188 | 3,455.070 | 2,840.566 | 226.706 | 8.558 | 408,184 |

For original, materialization samples are 93.993 / 48.573 / 47.099 ms; 32-key SSTORE samples are 148.287 / 77.548 / 92.173 ms. System CPU and faults also vary. A deterministic shape difference exists, but allocator/page placement, scheduling and cache effects are not separated by these spans. The lower aggregate CPU/wall ratios are compatible with reduced parallel utilization and memory stalls, without establishing either as the sole mechanism.

The most useful next measurement would be per-dispatch/per-worker total row entries, largest claimed weighted range, and materialization/message/bind spans with resource counters, or a separately reviewed bounded-entry job candidate under identical-proof parity. Merely counting weighted Boolean rows or padded SIMD groups does not explain the measured factor by itself.

## Reproduction artifacts

`inputs.json` hashes the retained report, all five statements and headers, and the metadata extractor/script/table. `catalogue-build-command.json` is the exact link invocation against the measured `e86e4cf` library, without recompiling the production crate. Run `python3 analyze.py` to regenerate the compact CSV/JSON analysis; it reads retained artifacts only. The raw measurement and independent audit remain unmodified in their original sibling directories. This analysis is not yet published; parent owns the bulk study publication.
