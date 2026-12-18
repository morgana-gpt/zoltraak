# Shift64 comparison: baseline runtime

The mask hybrid has much cheaper local chiplet checks in this run, but its
complete proof is slower at 65,536 shifts because of a separate field-weight
construction bottleneck. This baseline does not establish which design wins
after that implementation issue is removed.

Each visit is one independent 64-bit shift with amount below 64. This is a
complete `WordProgram` proof, including commitment, local chiplet checks,
authenticated matrix/layout transport and the final PCS opening. It is not a
full EVM benchmark and does not measure production witness generation.

The Boolean circuit commits three words per visit. The hybrid commits five:
amount, input, result, mask and conjunction. It derives the power in the
field-affine matrix without a sixth word. The
[exact two programs](https://github.com/morgana-gpt/zoltraak/blob/af7128c5f55f69a1839d8c8116cf98d19fe2a9fa/benchmarks/word-chiplets/shift_compare.rs#L123-L188)
and [outer proving timer](https://github.com/morgana-gpt/zoltraak/blob/af7128c5f55f69a1839d8c8116cf98d19fe2a9fa/benchmarks/word-chiplets/shift_compare.rs#L280-L350)
are published with the driver.

Both methods used the same frozen RCS library, System allocator, four native
workers and four Rayon workers. Counts were 1, 3, 63, 64, 65, 4,096 and 65,536,
in both directions, with one warm-up and three measured paired rounds. Both
worker counts were checked at runtime. All 84 measured and 28 warm-up proofs
verified. Separately, eight valid control proofs verified and 24 invalid or
trailing-data controls were rejected. A separate smoke run also passed.

## Complete proving wall time

Times below are medians in milliseconds. The timer surrounds the entire
proving call, including return-time buffer destruction. Generation of input
fixtures, frame construction, key preparation, disk writes and verification
are outside it and recorded separately.

| Shifts | Direction | Boolean | Mask hybrid |
| ---: | --- | ---: | ---: |
| 64 | left | 28.00 | 17.20 |
| 64 | right | 18.66 | 17.90 |
| 4,096 | left | 33.64 | 43.31 |
| 4,096 | right | 34.73 | 31.48 |
| 65,536 | left | 173.96 | 294.82 |
| 65,536 | right | 162.78 | 303.21 |

Small cases have substantial PCS-time variation. Three repeats do not justify
fine ranking there; the raw samples and their ranges remain in `report.json`.

## Where the large-case time goes

At 65,536 visits, medians in milliseconds:

| Direction | Method | Local chiplet IOPs | Batching and transpose | Word sumcheck and PCS | Outer total |
| --- | --- | ---: | ---: | ---: | ---: |
| left | Boolean | 111.80 | 27.84 | 28.23 | 173.96 |
| left | Mask hybrid | 11.45 | 227.27 | 43.47 | 294.82 |
| right | Boolean | 92.56 | 27.85 | 37.63 | 162.78 |
| right | Mask hybrid | 11.70 | 227.19 | 46.44 | 303.21 |

The baseline field claim builder repeatedly evaluates equality weights with
portable field operations, producing an avoidable O(N log N) stage. The
batching/transpose column includes that implementation cost. This run
preserves the baseline rather than attributing its cost to the hybrid's
mathematical relation. A subsequent runtime change requires a matched rerun.

The full report also accounts for layout compilation, primary packing, the
field matrix and secondary tiling, commitment and OOD, and remaining work.
The hybrid return/drop tail alone is about 4.6–4.7 ms at this size and is
already included in the outer total. Medians of stages do not necessarily sum
to the median total.

## Data size at 65,536 visits

| Quantity | Boolean | Mask hybrid |
| --- | ---: | ---: |
| Live committed word payload | 1.5 MiB | 2.5 MiB |
| Live image word payload | 1.5 MiB | 4.0 MiB |
| Padded image word payload | 1,573,328 B | 4,194,728 B |
| Median left proof stream | 177,632 B | 159,408 B |
| Median right proof stream | 177,920 B | 159,408 B |

At this count the PCS writes exactly the live primary payload; the remaining
domain is an implicit zero suffix. These are word payload sizes, not total
allocator or PCS workspace measurements.

## Reproducibility

`manifest.json` records the exact compiler command, frozen dependency hashes,
binary hash, source identifiers, CPU description, worker configuration,
24 GiB address-space limit and execution timestamps. Driver source was
af7128c5f55f69a1839d8c8116cf98d19fe2a9fa; actual linked RCS source was
4d8d203b93f6bf576067d5ad525e38edb05df262. No Cargo rebuild or other coordinated
agent benchmark ran concurrently with this measurement.

`report.json` retains every warm-up and measured sample, stage timers,
noncryptographic input checksums, shape counts and controls. `summary.csv`
contains the per-case repeat statistics. Full proof streams and the original
runtime copies remain on the shared server at
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/shift-compare-v1`;
binaries and proof streams are not committed to Git.

The checked summarizer can regenerate a fuller JSON summary:

```sh
python3 benchmarks/word-chiplets/summarize_shift.py \
  benchmarks/word-chiplets/shift-results-v1/report.json
```
