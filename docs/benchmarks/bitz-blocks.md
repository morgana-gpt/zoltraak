# Measuring BitZ in Osaka block proofs

These measurements cover the first change to scratch initialization.
See the subsequent [isolated BitZ measurements](bitz-compact.md) and
[prover measurements on the updated EVM program](prover-priorities.md).

The direct BitZ IOP accounted for **29.4% and 35.2%** of prover wall
time on two mainnet blocks. Parallel initialization cut those shares to
**16.1% and 18.6%**. Full prover time fell by 15.5% and 16.1%. All seven saved
proofs matched byte for byte after the change.

## Block measurements

Times are seconds. Reduction includes the IOP. The last column gives
the entire prover interval, excluding witness generation.

| Ethereum block | First writes | Live products | IOP | Reduction | Prover |
| --- | --- | ---: | ---: | ---: | ---: |
| 25,229,957 | Serial | 415,112 | 3.056 | 3.416 | 10.390 |
| 25,229,957 | Parallel | 415,112 | 1.417 | 1.781 | 8.779 |
| 24,697,070 | Serial | 1,019,601 | 7.119 | 7.943 | 20.198 |
| 24,697,070 | Parallel | 1,019,601 | 3.156 | 3.990 | 16.943 |

Each row is a single verified replay on an EPYC 7443P with 12 Rayon
workers and 48 witness workers. The original checkout was
`8859dbc62a11864dfeeac07841cf07deec981fe3`. The two inputs came from
the [ZisK Reth mainnet fixtures](https://github.com/0xPolygonHermez/zisk-eth-client/tree/8fcd4bda8ce4d55c9d69cbc10af486edab329342/bin/guests/stateless-validator-reth/inputs).
The input conversion preserved the parent and child hashes. The five
small cases included three unchanged Ethereum beacon-root vectors and
two CLZ cases adapted to the mainnet timestamp schedule. Before the change
they spent 7.7–9.9% of prover time in the IOP.

Key setup took about 77 seconds once per run and was shared across the
seven blocks. The generated witness crates used optimization level 0
to keep compilation within host memory. Witness generation alone took
110 and 195 seconds on the original mainnet runs. These measurements
cannot predict end-to-end latency with production witness settings.
The larger block spent 0.70 seconds more outside the reduction on the
second run. The isolated measurements below separate the repeatable
gain from run-to-run variation in other stages.

| Share of logical Boolean targets | 25,229,957 | 24,697,070 |
| --- | ---: | ---: |
| All trie components | 38.7% | 36.4% |
| Branch processing alone, included above | 35.2% | 32.9% |
| Code advice step | 32.4% | 26.7% |

The trie was the largest group on both blocks. Counting targets gives
a useful ranking for profiling. It cannot attribute an exact fraction
of the joint quadratic-layer time to one group. Mul256 also contributed
4.1% and 5.2% of witness bits and 5.4% and 6.7% of permutation bits.

## Replay

Use the [block build and input instructions](../review/evm-block.md).
Keep the witness compiler settings, CPU flags and worker counts fixed
across comparisons. After generating the block crates and defining
`block_cargo`, run from the repository root with the two expected hashes,
raw block and witness paths set in the shell.

```sh
block_cargo build --locked --release --manifest-path examples/evm_block/Cargo.toml --features timings
out=$(mktemp -d)
exe="${CARGO_TARGET_DIR:-$PWD/target}/release/evm-block"
RAYON_NUM_THREADS=12 EVM_BLOCK_STATS="$out/components.json" \
  "$exe" prove "$parent" "$child" "$block" "$witness" "$out/proof.json" 2>"$out/timings"
"$exe" verify "$parent" "$child" "$out/proof.json"
grep -F 'Verified block throughput' "$out/timings"
grep -E '(Block prover|Mul256|BitZ scratch|Prove GKR).*close' "$out/timings"
```

With `timings` enabled, successful verification produces a
`Verified block throughput` event. It reports the block number, execution
gas used, elapsed seconds and gas/s for proving and for the pipeline from
witness generation through verification. Key setup and file I/O are
outside both intervals. Gas excludes blob gas. Divide gas/s by one million
for Mgas/s. For several blocks, divide total gas by total elapsed time.

The CLI formats diagnostic spans on stderr. Formatting can affect
short runs. The tables above use a lightweight subscriber recording
selected elapsed times with one key shared across all inputs.
Use the busy time on the closing event **for that span**. An inner
event also prints its parents. The intervals nest as follows.

- `Block prover` covers the call to the tiled prover. It excludes key
  construction, witness generation, packing, verification and file I/O.
- `Mul256 reduction` includes gathering compact tiles, the nested proof,
  absorbing its transcript, column projection and the product opening.
- `Mul256 to binary` covers only the nested BitZ proof. It reports the
  live call count and the power-of-two domain.
- `Prove GKR` includes `BitZ scratch`. A fresh workspace pays for first
  writes. Reusing an already large workspace avoids that cost.

Divide each interval by the prover time. Adding nested intervals counts
the same work twice. Commitment, tuple processing, tiling and PCS opening
also process Mul256 data. Their entire times cannot be assigned to Mul256.

To reproduce the Boolean target counts, join the optional static component
export to the saved proof by component index. Sum over every physical path,
including paths with the same symbol.

```sh
python3 - "$out/components.json" "$out/proof.json" <<'PY'
import collections, json, sys
components = json.load(open(sys.argv[1]))["components"]
counts = json.load(open(sys.argv[2]))["counts"]
totals = collections.Counter()
for component, calls in zip(components, counts, strict=True):
    totals[component["name"]] += component["boolean_targets"] * calls
print("all", sum(totals.values()))
print("trie", sum(v for k, v in totals.items() if k.startswith("evm::trie::")))
print(totals.most_common(8))
PY
```

Boolean targets measure logical work. They do not separate elapsed time
inside the shared quadratic layer.

## Fit the local model

Use a release build. The following commands require Python 3.10 or newer
and NumPy. The Rust example uses ordinary Boolean, field, wide tuple, many
tuple, wide witness, Keccak and Mul256 workloads. The first argument is
the number of trials. The remaining arguments are instance counts.

```sh
export RUSTFLAGS="-C target-cpu=native" RAYON_NUM_THREADS=12
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo run --release --locked --example prover_cost -- 3 32768 65536 131072 196608 > standalone.csv
python3 scripts/fit_prover_cost.py standalone.csv --stats "$out/components.json" \
  --block "$child" "$prover_ms" "$out/proof.json"
```

Use the busy time of the complete block prover in milliseconds for
`prover_ms`. Repeat `--block ID MS PROOF` for more proofs from the same
program. Use `--holdout ID` to exclude a block from training while still
printing its prediction. Do not mix different worker settings or
implementations in the same fit.

Each standalone case supplies a repeated valid frame with matching WG2
images. The ordinary gates check all-one bits or the field identity
1 × 1 = 1. Custom callers send a constant tuple matched by the custom
component's receive port. Every timed proof is verified outside the
timer. The reported measurement is the median time to prove after packing.
These small standalone programs use explicit matrices. The block uses
V-SPARK and a much larger component registry.

| Factor | Unit per invocation |
| --- | --- |
| Permutation | Total logical I/O bits across both sides |
| Tuples | Total number of slots on both sides, including custom ports |
| Boolean R1CS | Boolean targets including internal holes |
| Witness | Witness bits including the committed Keccak midpoint |
| Field R1CS | Extension-field targets |
| Keccak | One callable permutation |
| BigMul | One live 256 × 256 multiplication |

All seven columns are counts multiplied by calls and summed over components.
A Mul256 instance contributes 1,024 witness bits, 1,152 receive bits and one
receive tuple as well as one BigMul. The caller accounts for the send.
Consequently the BigMul coefficient measures the residual slope after
the model has charged for those shared resources. A fitted share divides
that term by **predicted** time. A measured share divides the nested
timer by **observed** time.

The primary fit uses ordinary least squares through the origin, giving
equal weight to squared errors in milliseconds. Column normalization
changes the numerical conditioning only. The optional `--offsets` fit
adds separate fixed costs for standalone and block proofs. Coefficients
are unconstrained so that an unstable or negative estimate stays visible.

## Scratch allocation experiment

In a cold block proof the GKR workspace starts empty. With 16-byte field
elements the largest layer needs 8 KiB per multiplication rounded to a
complete group of columns. The buffer size depends on the live prefix.
The group rounding is much smaller than padding the entire batch to the
next power of two.

On an AMD EPYC 7443P with 12 Rayon workers, the isolated synthetic
benchmark gave the following results. The IOP columns are medians of
four trials per build, in two runs of two trials each with the build
order reversed. A separate timer around scratch growth used three trials
per build. Those diagnostic runs were made while other compilation or
single-threaded witness work was in progress. Treat the small differences
between runs as noise.

| Products | Scratch GiB | Original first writes | Parallel first writes | Original IOP | Parallel IOP |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 415,112 | 3.19 | 1.927 s | 0.188 s | 3.112 s | 1.420 s |
| 1,019,601 | 7.78 | 4.637 s | 0.445 s | 7.418 s | 3.253 s |

The change splits the initial zero fill across Rayon workers for empty
buffers of at least 16 MiB. Each job handles at least 1 MiB. Small buffers,
growth of a populated workspace and single-worker runs keep the serial
path. Scratch capacity requirements, the proof relation, transcript,
verification and column layout stay the same.

Additional isolated timings put the final GKR leaf layer at 0.353 s and
0.846 s respectively, about one quarter of the remaining IOP time. This
is the next place to profile memory traffic. Raising the worker count to
24 brought the IOP medians to 1.340 s and 3.129 s. At 48 workers they
were 1.362 s and 3.130 s. The host has 24 physical cores.

## Host fit and limits

[Baseline data](bitz-base.csv) and [parallel data](bitz-new.csv) each
contain 28 standalone medians at the four counts above and seven block
runs. The five small blocks and all standalone rows form the training
set. Both mainnet blocks were held out. The model sees no mainnet
prover times during this fit. To reproduce the two fits, run

```sh
for data in docs/benchmarks/bitz-{base,new}.csv; do
  python3 scripts/fit_prover_cost.py "$data" --holdout 25229957 --holdout 24697070
  python3 scripts/fit_prover_cost.py "$data" --holdout 25229957 --holdout 24697070 --offsets
done
```

| Factor | Serial ns/unit | Parallel ns/unit |
| --- | ---: | ---: |
| Permutation bit | 0.02135 | 0.02177 |
| Tuple | 23.156 | 23.134 |
| Boolean target | 0.86537 | 0.87842 |
| Witness bit | 0.29190 | 0.29304 |
| Field target | 97.161 | 96.947 |
| Keccak | 1,744 | 1,791 |
| BigMul | 8,941 | 4,751 |

| Block | First writes | Predicted prover | Total error | Predicted BigMul share | Measured IOP share |
| --- | --- | ---: | ---: | ---: | ---: |
| 25,229,957 | Serial | 12.444 s | +19.8% | 29.8% | 29.4% |
| 24,697,070 | Serial | 25.737 s | +27.4% | 35.4% | 35.2% |
| 25,229,957 | Parallel | 10.801 s | +23.0% | 18.3% | 16.1% |
| 24,697,070 | Parallel | 21.647 s | +27.8% | 22.4% | 18.6% |

BigMul was a useful signal for prioritizing the IOP. The original
predicted BigMul durations were 3.712 and 9.116 seconds, both too high.
The percentages match in part because the predicted total was also high.
Refit after changing the implementation. Use the direct timers to decide
whether an optimization works.

Adding intercepts gave a baseline block overhead of 197 ms and reduced
the total errors to +13.9% and +20.5%. Fitting with one mainnet block
and holding out the other reduced absolute total error to about 8% but
made the permutation-bit coefficient negative in both directions.
Removing one holdout also raised the scaled condition number from 3.57
to 17.1 or 33.9. The seven columns share correlated work on the two
large samples. Neither block exercises field rows, so only the standalone
runs determine that coefficient. More varied full blocks would be
needed to generalize these absolute timings.
