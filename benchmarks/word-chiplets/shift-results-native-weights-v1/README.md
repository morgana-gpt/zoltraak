# Shift64 comparison after native challenge-weight construction

The mask + And64 + FieldMul64 hybrid takes about 58–62 ms to prove 65,536
independent shifts, versus 126–137 ms for the local Boolean mux circuit in
this matched run. The comparison includes commitment and the final PCS
opening. Every saved proof stream is byte-for-byte identical to the baseline;
the change accelerates the prover without removing protocol stages.

This is an isolated `WordProgram` benchmark with raw amounts below 64. It does
not execute EVM bytecode, model gas, handle the full 256-bit shift amount, or
measure production witness generation. Each program has one active source
component. The Boolean program uses one Shift mode; the hybrid uses one Mask
mode plus And64 and FieldMul64. It samples no Add mode and does not measure
fragmentation across the full registry. The dedicated Boolean Shift remains
only a historical comparison; the chosen canonical DSL uses the hybrid.

## Matched experiment

Both methods used System allocation, four native workers and four Rayon
workers, explicitly fixed and observed. The driver, deterministic input corpus,
counts, warm-ups, paired order and repeat count match the earlier run. Counts
are 1, 3, 63, 64, 65, 4,096 and 65,536 in both directions, with one warm-up and
three measured paired rounds per case and method.

All 84 measured and 28 warm-up full proofs verified. The eight valid control
proofs and 24 invalid/trailing controls passed again. All 112 saved warm-up and
measured streams match their baseline SHA-256 hashes, as recorded in
`proof-comparison.json`; the four separate smoke streams also match.

The fixed runtime builds dense equality weights with
[native field tensor expansion](https://github.com/morgana-gpt/zoltraak/blob/af7f55c009d4a6ff4f2764c276b36406474ced9f/src/word_chiplets/weight_table.rs#L1-L53)
and [shares the FieldMul64 equality table across its three port scales](https://github.com/morgana-gpt/zoltraak/blob/af7f55c009d4a6ff4f2764c276b36406474ced9f/src/word_chiplets/rs64_field.rs#L41-L69).
This removes the earlier O(N log N) per-address portable field evaluation.

## Complete proving wall time

Median milliseconds, including return-time buffer destruction:

| Shifts | Direction | Boolean | Mask hybrid |
| ---: | --- | ---: | ---: |
| 64 | left | 27.42 | 15.47 |
| 64 | right | 18.47 | 17.49 |
| 4,096 | left | 31.65 | 32.42 |
| 4,096 | right | 30.20 | 20.56 |
| 65,536 | left | 125.57 | 58.17 |
| 65,536 | right | 136.63 | 61.67 |

At 65,536 shifts the measured repeat ranges were 122.04–128.42 ms Boolean and
54.75–63.28 ms hybrid for left shift; 122.88–142.72 ms Boolean and 60.19–61.96 ms
hybrid for right shift. The ratio of the two median proving times is 2.16 for
left shift and 2.22 for right shift. Small cases are dominated by variable PCS
work; three repeats do not justify fine ranking there.

## Large-case stage accounting

At 65,536 shifts, medians in milliseconds:

| Stage | Left Boolean | Left hybrid | Right Boolean | Right hybrid |
| --- | ---: | ---: | ---: | ---: |
| Primary packing | 0.49 | 0.85 | 0.49 | 0.86 |
| Field matrix and secondary tiling | 0.75 | 2.24 | 0.74 | 2.26 |
| Commitment and OOD | 3.85 | 4.67 | 3.23 | 4.51 |
| Local chiplet IOPs | 89.80 | 10.99 | 90.15 | 10.33 |
| Batching and matrix transpose | 5.02 | 10.51 | 4.95 | 10.33 |
| Word sumcheck and PCS opening | 25.78 | 28.24 | 36.98 | 31.95 |
| Other, including return/drop tail | 0.07 | 0.06 | 0.07 | 0.06 |
| Outer proving total | 125.57 | 58.17 | 136.63 | 61.67 |

Layout compilation is below 0.003 ms and recorded separately in the raw report.
Stage medians do not necessarily sum to the median total. Relative to the
baseline, the hybrid's batching/transpose stage fell from about 227 ms to
10–11 ms; Boolean fell from about 28 ms to 5 ms. The larger hybrid transport
cost is outweighed by its smaller local nonlinear IOP in this homogeneous
large batch. This does not establish the same ratio for a fragmented EVM mix.

Fixture generation, method-specific frame construction, program preparation,
verification, file writes and progress output are outside the proving timer.
Median verification at 65,536 shifts is about 5.2 ms Boolean and 4.8 ms hybrid.

## Word and proof sizes

At 65,536 visits:

| Quantity | Boolean | Mask hybrid |
| --- | ---: | ---: |
| Committed primary words per visit | 3 | 5 |
| Live image words per visit | 3 | 8 |
| Live committed word payload | 1.5 MiB | 2.5 MiB |
| Live image word payload | 1.5 MiB | 4.0 MiB |
| Padded image word payload | 1,573,328 B | 4,194,728 B |
| Median left proof stream | 177,632 B | 159,408 B |
| Median right proof stream | 177,920 B | 159,408 B |

The hybrid commits only mask and conjunction auxiliaries; its power remains a
field-affine image. All size figures and proof bytes are unchanged from the
baseline. Payload sizes exclude allocator metadata, PCS tables and local
chiplet workspace. At this count PCS lane padding adds no written primary
words, while the remaining PCS domain is an implicit zero suffix.

## Reproducibility

Actual linked RCS source is af7f55c009d4a6ff4f2764c276b36406474ced9f; driver
source is b3d3751fb0909ef4f42b1b1be8f152302c94cb9a. `manifest.json` records the
exact compiler command, all frozen dependency hashes, binary hash, CPU,
24 GiB address-space limit and timestamps. No coordinated agent build or
benchmark ran concurrently.

`report.json` contains all raw samples and control results; `summary.csv`
contains repeat statistics; `proof-comparison.json` binds the baseline and
rerun proof hashes. Full proof streams and frozen runtime copies remain at
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/shift-compare-native-weights-v1`.
They are not committed as generated binaries or proof artifacts.
