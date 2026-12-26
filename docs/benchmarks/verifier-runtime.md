# Verification time for saved block proofs

With a resident key, verifying a mainnet proof took **159.04 ms on one
core and 144.66 ms on twelve** on average. The final V-SPARK check took
about 77 ms on both. Most of the speedup came from converting BitZ images.
These measurements isolate verification from the witness generator and
prover. Each run reads proofs and builds the key once, then decodes the
proof JSON outside the verification timer. Decoding averaged 1.42 ms.

## Latency by block

Each cell is the median of 25 timed checks in the ordinary release build.
The byte count covers the proof payload. The Osaka cases illustrate the
cost of checking small statements and are excluded from mainnet averages.

| Block or case | Execution gas | Live Mul256 | Proof bytes | 1 core ms | 12 cores ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 415,112 | 344,609 | 148.34 | 137.06 |
| 24,697,070 | 17,435,221 | 1,019,601 | 407,809 | 153.68 | 142.04 |
| 24,626,900 | 16,338,083 | 787,058 | 424,289 | 151.70 | 140.32 |
| 24,628,608 | 12,907,474 | 486,804 | 362,353 | 149.01 | 137.42 |
| 24,697,073 | 22,277,128 | 1,576,316 | 416,737 | 192.25 | 168.73 |
| Osaka 1346 | 116,624 | 3,189 | 195,201 | 91.62 | 90.81 |
| Osaka 0 | 26,011 | 3,242 | 191,961 | 90.74 | 89.93 |

## Where the time goes

The instrumented build averaged 158.55 ms and 144.80 ms over 125 timed
mainnet checks per configuration. The table uses means, with each interval
counted once. Each share divides its total by total verification time.

| Phase | 1 core ms | Share | 12 cores ms | Share |
| --- | ---: | ---: | ---: | ---: |
| Program tensor | 76.80 | 48.4% | 76.64 | 52.9% |
| BitZ / Mul256 | 48.54 | 30.6% | 34.85 | 24.1% |
| Tiling matrix evaluations | 21.15 | 13.3% | 21.15 | 14.6% |
| WHIR opening | 5.40 | 3.4% | 5.48 | 3.8% |
| Keccak prefix | 2.66 | 1.7% | 2.69 | 1.9% |
| Common quadratic layer | 2.97 | 1.9% | 2.98 | 2.1% |
| Affine contraction | 0.54 | 0.3% | 0.54 | 0.4% |
| Tiled header and hash | 0.38 | 0.2% | 0.38 | 0.3% |
| Remaining work | 0.11 | 0.1% | 0.11 | 0.1% |

The [V-SPARK evaluator](https://github.com/morgana-gpt/zoltraak/blob/395e35f3e0c0e071b87775f12422499e972fbe10/src/vspark/opening.rs#L45-L67)
walks the program's steps for every block. This nested interval averaged
75.50 and 75.34 ms. Even the small Osaka proofs spent about 76 ms on
the entire program tensor check.

The next table breaks down the BitZ row above. The
[image conversion](https://github.com/morgana-gpt/zoltraak/blob/395e35f3e0c0e071b87775f12422499e972fbe10/bitz/src/lib.rs#L58-L91)
uses Rayon on larger inputs. It saved 18.16 ms, partly offset by increases
in the other steps. The
[row opening](https://github.com/morgana-gpt/zoltraak/blob/395e35f3e0c0e071b87775f12422499e972fbe10/src/verifier/bitz.rs#L74-L96)
still took about 22 ms.

| Within BitZ | 1 core ms | 12 cores ms |
| --- | ---: | ---: |
| Weights | 2.094 | 3.829 |
| Reconstruction | 0.123 | 0.231 |
| Images | 21.152 | 2.988 |
| GKR | 0.453 | 0.877 |
| Terminal | 1.827 | 3.345 |
| Row opening | 21.497 | 21.618 |
| Remaining BitZ work | 1.395 | 1.958 |

## Reproduction

The [saved-proof example](https://github.com/morgana-gpt/zoltraak/blob/395e35f3e0c0e071b87775f12422499e972fbe10/examples/evm_block/examples/verify_cost.rs#L14-L60)
takes a trial count and one or more triples of expected parent hash,
expected child hash and proof path. Use the generated EVM block crates
for the matching program. Append a triple per additional proof.

```sh
RAYON_NUM_THREADS=12 RUSTFLAGS="-C target-cpu=native" \
CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
taskset -c 0-11 cargo run --locked --release \
  --manifest-path examples/evm_block/Cargo.toml --example verify_cost \
  --features profile-verifier -- 25 "$PARENT" "$CHILD" "$PROOF_JSON"
```

For one core, use CPU 0 and one Rayon worker. For plain timings omit the
feature flag and its value. The AMD EPYC 7443P ran one benchmark process
at a time in the order plain 1, profiled 1, profiled 12, plain 12. The
release builds used nightly-2026-12-09 and compiled the two unused generated
witness crates at optimization level zero with 256 codegen units.
The verifier executed no witness generation or cross-checks in those crates.

[All 728 successful checks](verifier-runtime.csv) include trial zero, the
discarded warm-up for each proof. Trial order cycles through all seven
cases. Phase columns give inclusive milliseconds. In particular the
tiling and PCS timer contains the matrix and WHIR timers, the program
tensor timer contains the V-SPARK evaluator, and the BitZ timer contains
the six named substeps. Blank phase columns indicate a plain run.
