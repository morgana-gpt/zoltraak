# Complete word-shift protocol comparison

`shift_compare.rs` compares two complete `WordProgram` proofs of the same
64-bit left or right shift, with a raw amount below 64. This is an isolated
protocol benchmark; it does not execute full EVM bytecode or include the
256-bit amount handling performed by an EVM frontend.

The Boolean program commits `[amount, input, result]` and sends these three
words to the six-stage local Shift64 mux circuit. It has 384 Boolean products
per shift. Its local intermediate wire state is produced inside the chiplet.

The hybrid commits `[amount, input, result, mask, conjunction]`. Its three
families are Mask64, And64 and FieldMul64, with eight image words per shift.
The power is derived by the field-affine matrix and is never committed as a
sixth word. With K = GF(2^64), field polynomial X^64 + X^4 + X^3 + X + 1,
and p = 1 + (X + 1)m:

| Direction | Mask m | And64 relation | FieldMul64 relation |
| --- | --- | --- | --- |
| Right | low `amount` bits set | c = input & ~m | p · result = c |
| Left | low `64 − amount` bits set | c = input & m | p · result = K(0x1b) · c |

Mask64 uses 63 Boolean products and a terminal linear check. And64 checks
64 bit products. FieldMul64 checks one K-field product. These counts describe
different local relations; they do not imply a timing ratio.

For N shifts, Boolean and hybrid have respectively 3N and 5N live committed
K words, and 3N and 8N live image K words. The report also records secondary
tiling padding and the PCS lane padding. Its `derived_written_bytes` field
comes from the current PCS shape formula; the rest of the commitment domain
is an implicit zero suffix. These figures exclude allocator metadata, PCS
tables and local chiplet workspaces.

## Running

Build the explicit binary using the desired allocator configuration:

```sh
cargo build --release --manifest-path tools/evm-message-proof/Cargo.toml \
  --features experimental-word-chiplets --bin word-shift-compare
RAYON_NUM_THREADS=4 path/to/word-shift-compare fresh-output \
  --workers 4 --counts 1,3,63,64,65,4096,65536 --warmups 1 --repeats 5
python3 benchmarks/word-chiplets/summarize_shift.py fresh-output/report.json
```

Omit the optional `audit-jemalloc` feature for the System allocator. The driver
sets both worker pools explicitly and records their observed sizes. It refuses
a conflicting `RAYON_NUM_THREADS` value. Run only one timed process at once.
Keep CPU placement, resource limits, library build and allocator identical
between the two methods. Record the exact source commit, compiler command,
binary/library hashes, CPU information and resource limits alongside the
output. Setting `BENCHMARK_DRIVER_COMMIT` and `BENCHMARK_LIBRARY_COMMIT` in the
compiler environment embeds source identifiers into the JSON report.

Both methods in each pair receive identical deterministic shift inputs.
Every complete 64-visit block covers every amount, with 0 and 63 first.
Each measured round uses fresh inputs; the paired order alternates and the
case order rotates. The report saves input checksums as noncryptographic
diagnostics and retains all proof streams. The summarizer checks matching
pair inputs, repeated public shapes and reproducible stage totals.

## Timers and validation

The main timer surrounds `prove_profiled` and ends after the call returns,
including return-time buffer destruction. Its nonoverlapping stage breakdown
is layout compilation, primary packing, field matrix plus secondary tiling,
commitment plus OOD, each local family, claim batching plus matrix transpose,
and the final word sumcheck plus PCS opening. The difference between the
outer timer and these stages is `other_ms`. `return_and_drop_tail_ms` is the
portion after the runtime's internal total timer. The latter is part of
`other_ms`; it must not be added again. Medians of individual stages do not
necessarily sum to the median total.

Synthetic input generation, method-specific frame construction, program
preparation and verification have separate timers and are outside proving.
Disk writes and progress output happen after verification and outside these
timers. This driver does not claim to measure production witness generation.

Every warm-up and measured proof is verified through the full commitment and
opening protocol. Untimed controls separately cover amounts 0 and 63 in both
directions and methods, wrong results, amount 64 and trailing proof bytes.
Controls distinguish a prover error from an invalid proof rejected by the
verifier. No result is a claimed efficiency win before measurements.

`samples.json` is updated after each sample. On completion, `report.json`
contains all raw measurements; public source matrices are saved alongside it. The summary script
writes `summary.json` and `summary.csv`, excluding warm-ups and controls from
timing statistics. It reports repeat minimum, median and maximum, and paired
Boolean/hybrid wall-time ratios. A ratio above 1 favors the hybrid.
