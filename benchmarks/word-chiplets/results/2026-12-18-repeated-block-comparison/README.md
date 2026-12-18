# Repeated-block prototype: complete arithmetic and EVM comparison

The prototype accepts complete proofs with tightly packed component frames and
one direct repeated affine map to chiplet ports. Its first implementation is
slower than the best measured existing backend on every workload here. It
removes the transport tilings from the proving/verification paths, but still
materializes dense terminal weights and uses the existing dense word opening.
These results establish a working baseline, not a performance improvement.

## Matched arithmetic

Complete prover medians, milliseconds:

| Workload | Old RCS/Rs64 | Dyadic factored | Dyadic staged | Repeated blocks |
|---|---:|---:|---:|---:|
| Few large | 134.10 | 126.63 | 177.13 | 400.29 |
| Many small | 170.11 | 189.76 | 182.39 | 360.85 |
| Skewed | 194.07 | 410.05 | 194.02 | 356.94 |
| One million ADD | 227.03 | 225.06 | 345.50 | 786.91 |

Complete verifier medians, milliseconds:

| Workload | Old RCS/Rs64 | Dyadic factored | Dyadic staged | Repeated blocks |
|---|---:|---:|---:|---:|
| Few large | 5.20 | 4.97 | 6.83 | 138.78 |
| Many small | 5.08 | 8.39 | 7.31 | 128.98 |
| Skewed | 5.86 | 12.46 | 8.18 | 126.26 |
| One million ADD | 4.65 | 4.58 | 5.70 | 349.62 |

Each mixed workload has 262,144 ADD and 262,144 AND invocations, 128 declared
components per family and the same public entry receipt. Counts are one
active component per family; 128 × 2,048; or 196,608 + 4 × 517 + 123 × 516.
There are 1,572,865 primary words in every mixed cell. The homogeneous anchor
has 1,048,576 ADD invocations and the receipt, using 3,145,729 primary words.
All backends use identical salted frames and public inputs.
These arithmetic fixtures use nonoverflowing 64-bit integer ADD and 64-bit
bitwise AND, rather than complete EVM opcode execution.

The new layout does not save primary words: the existing dyadic primary also
packs exactly the live word count. It changes ordering and linking. The
prototype sends no trace-sized coefficient hints. For example, the median
million-ADD proof is 215,472 bytes versus 214,972 for dyadic factored, despite
the deliberately linear verifier computation.

## Connected EVM

Complete prover medians, milliseconds, using the current 379-source catalogue:

| Iterations | Execution gas | Dyadic default | Dyadic factored | Dyadic staged | Repeated blocks |
|---|---:|---:|---:|---:|---:|
| 1,024 | 45,064 | 197.64 | 257.53 | 231.28 | 293.34 |
| 2,048 | 90,120 | 315.72 | 471.21 | 294.04 | 506.11 |
| 3,072 | 135,176 | 380.44 | 630.63 | 359.12 | 640.09 |
| 4,096 | 180,232 | 472.77 | 486.73 | 417.65 | 817.14 |

Complete verifier medians, milliseconds:

| Iterations | Dyadic default | Dyadic factored | Dyadic staged | Repeated blocks |
|---|---:|---:|---:|---:|
| 1,024 | 121.41 | 21.62 | 49.10 | 131.19 |
| 2,048 | 123.34 | 22.28 | 49.40 | 229.62 |
| 3,072 | 177.47 | 23.49 | 49.72 | 388.39 |
| 4,096 | 128.20 | 22.38 | 50.52 | 358.85 |

Witness generation is outside the prover timer: its medians are 141.00,
282.95, 421.58 and 570.64 ms. Primary words are 624,815, 1,249,455, 1,874,095
and 2,498,735. Sources, frames and public resource boundaries are identical
within each comparison. The loop exercises actual arithmetic, stack, fetch
and control components, with explicit initial/final snapshots. Its twelve
visited bodies do not include storage authentication, signatures or Keccak.
Declared zero-visit BE sources remain in every key. This is not a signed
transaction or full-block benchmark, and its execution gas is not receipt gas.
No old-RCS EVM backend is measured in this table.

The 4,096-iteration repeated proof median is 236,064 bytes, versus 236,352 for
dyadic factored and 238,852 for staged. This small proof-size difference does
not offset the measured prover regression.

## Measured costs and bounded next work

Selected independent phase medians, milliseconds:

| Workload / backend | Matrix application and routing | Batching and adjoint | Opening |
|---|---:|---:|---:|
| Few large / dyadic factored | 2.95 | 0.11 | 50.75 |
| Few large / repeated | 36.41 | 144.03 | 142.55 |
| Million ADD / dyadic factored | 11.05 | 0.07 | 77.23 |
| Million ADD / repeated | 89.38 | 325.59 | 238.57 |
| EVM 4,096 / staged | 17.49 | 201.60 | 57.05 |
| EVM 4,096 / repeated | 149.89 | 349.89 | 176.03 |

These are separate medians and must not be summed into an outer median.
Stage boundaries differ: factored coefficient work can occur inside opening,
while staged linking work is included in its batching stage. The legacy
profile field `matrix_and_secondary_tiling_ms` means only direct matrix
application in repeated mode; it does not imply that T2 was executed.

Source inspection identifies avoidable work in this baseline: the segmented
writer searches for the target segment per produced scalar; the generic
adjoint performs full extension multiplication for unit coefficients and zero
constants; and dense terminal weights include ports whose complete image row
is zero. Their individual timing contributions have not been isolated. A
bounded follow-up can specialize these cases while retaining exact proof
streams. No such improvement is included in these numbers. The full-primary
closing sumcheck and dense terminal-weight materialization also remain real
costs; this report makes no claim that the small specializations will remove
the complete gap.

## Validation and reproduction

The [complete backend gate](../2026-12-18-repeated-block-gate/README.md) passed
28 valid repeated proofs, 14 actual false proofs and its malformed/key/mode
controls, including both Keccak adapters and midpoint obligations. The
verifier-only configuration compiled; that check was not a portable execution
of the complete proof suite.

The arithmetic comparison adds 80 valid sampled proofs, 16 byte-identical
traced repeats, 44 newly generated false-proof rejections, 80 trailing-byte
rejections and 40 wrong-transport-key rejections. All 36 retained old/factored/
staged mixed proof anchors match exactly. The EVM comparison adds 80 valid
sampled proofs, 16 byte-identical plain/profiled repeats, 48 actual false-proof
rejections, 80 trailing-byte rejections and 40 wrong-layout-key rejections.

One process at a time uses four native workers, four Rayon workers, System
allocation and a 24 GiB address-space cap. Each cell has one warmup and four
fresh measured salts; each backend occupies each measured position once.
Both suites use the same actual 92 frozen Cargo artifacts compiled at
`2d557e184eabe928587c70f8411b6f1dd08aa0a6`. Security parameters and complete
proof stages are unchanged. Packing, commitment/OOD, chiplet proofs, resource
permutation, selected linking/opening and return cleanup are included. Witness
generation, source/key preparation and proof-file writes are separate.
The repeated selector currently follows historical constructor key admission;
that preparation can construct a baseline dyadic layout, outside these prover
timers. Its repeated proving/verifying paths construct no dyadic tiles.

The [selector](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/protocol.rs#L408-L443),
[repeated block construction](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/repeated_transport.rs#L135-L175)
and [exact dense verifier](https://github.com/morgana-gpt/zoltraak/blob/2d557e184eabe928587c70f8411b6f1dd08aa0a6/src/word_chiplets/protocol.rs#L990-L1007)
are the measured implementation. [Arithmetic manifest](arithmetic-manifest.json),
[arithmetic summary](arithmetic-summary.json), [EVM manifest](evm-manifest.json),
[ranges](ranges.csv) and eight raw reports retain commands, source/library/
input/proof hashes, public statements and phase profiles. Ranges are
descriptions of four samples, not confidence intervals. Proofs and executables
remain outside Git in the `repeated-block-matched-v1` and
`repeated-block-evm-v1` artifact directories. No default backend was changed.
