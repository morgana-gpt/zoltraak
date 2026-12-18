# Genuine one-pack Rs64 pilot

The retained one-live-instance calibration adds about 1.57 µs of complete conditional-local reduction per additional Boolean row-pack between 1,024 and 4,096 rows. The affine-zero calibration adds about 1.51 µs per row-pack. Genuinely zero AND rows are elided before message/fold and show a much smaller 0.086 µs per nominal row-pack over that interval. These are measured row-count increments, including the remaining local reduction, not a forced-retained-zero multiplication kernel or a per-component transcript charge.

The atomic one-row conditional proof takes roughly 0.08–0.10 ms. That mostly shared reduction/transcript floor must not be multiplied by the number of rows or independently charged to every component in a complete proof. Production combines the retained rows of all components into one Rs64 message/fold and shares normalization/transcript work.

## Boundary and patterns

The pilot uses the actual frozen native production kernels from commit `74f7da4fa67f2c29d69c0b5fbdc71f8851c16675`, with four native workers, four Rayon workers and a 24 GiB address-space cap. Only the standalone driver is compiled; no backend is rebuilt. `Prepared` accepts genuine N = 1 and N = 64. Both allocate one u64 ABC pack per row and use a 64-point instance cube; no N = 256 substitute occurs. [Actual production preparation](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/axis_bench/quadratic.rs#L38-L108).

| Pattern | Packed ABC for each selected row | Nominal / retained row-packs |
| --- | --- | --- |
| Zero AND | `(0, 0, 0)` | R / 0 |
| One-live AND | `(1, 1, 1)` | R / R |
| Affine-zero witness | `(1, 0, 0)` at N = 1; `(MAX, 0, 0)` at N = 64 | R / R |

One-live AND puts a = b = c = MAX in the first instance of every independent word triple. Thus all 64 bit-rows per word are retained; setting only the input word's low bit would retain only one of those rows. At N = 64 the remaining 63 explicit source frames are zero; at N = 1 those positions are inactive padding. Their packed Boolean ABC arrays are identical for this homogeneous AND source. [Witness and independent ABC inspection](https://github.com/morgana-gpt/zoltraak/blob/ab9d5b4468a934db7def73d178cf42c48f6e1da0/benchmarks/word-chiplets/zero_pack_pilot.rs#L14-L50).

The affine fixture checks A = 1, B = x, C = x with x = 0. It is a valid zero witness with nonzero ABC. Constants are masked to the actual live count, so N = 1 and N = 64 produce different A words. This pattern is timed locally, rather than merely asserted as an inspection example. [Pattern construction and complete local proof](https://github.com/morgana-gpt/zoltraak/blob/ab9d5b4468a934db7def73d178cf42c48f6e1da0/benchmarks/word-chiplets/zero_pack_pilot.rs#L52-L99).

Production removes rows whose three ABC packs are zero before the Rs64 message/fold. The zero result therefore measures detection/elision plus the complete remaining reduction. No forced-retained-zero kernel is presented as measured. The local proof retains actual Fiat–Shamir challenges, grinding, cubic rounds, all six normalization rounds, transcript reading and an independent known-ABC endpoint check. It is conditional on known ABC; it contains no commitment or PCS and is not an end-to-end proof. [Production shared row collection and message/fold](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L248-L302).

## Unsubscribed local measurements

Each cell has one warmup and four fresh measured contexts. Primary samples have no tracing subscriber. A separate same-salt traced diagnostic is verified and must reproduce the retained untraced proof bytes exactly. Its stage times are labeled as diagnostics and are never substituted into the untraced wall medians.

Complete conditional-local reduction, median milliseconds:

| Boolean rows R | N | Zero/elided | Retained one-live AND | Affine-zero witness |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 1 | 0.101 | 0.085 | 0.083 |
| 64 | 1 | 0.093 | 0.207 | 0.205 |
| 1,024 | 1 | 0.170 | 1.723 | 1.726 |
| 4,096 | 1 | 0.433 | 6.559 | 6.355 |
| 1 | 64 | 0.076 | 0.083 | 0.084 |
| 64 | 64 | 0.091 | 0.202 | 0.205 |
| 1,024 | 64 | 0.168 | 1.779 | 1.722 |
| 4,096 | 64 | 0.453 | 6.562 | 6.180 |

For N = 1, dividing the difference between the 4,096-row and 1,024-row medians by 3,072 gives 1.57 µs per additional retained AND row-pack, 1.51 µs per affine-zero row-pack, and 0.086 µs per nominal elided row-pack. Those increments also include changed row-axis rounds; they are not a claim that every isolated row incurs an independent 0.08 ms transcript. Atomic-scale noise is visible in the four-sample ranges and no fine distinction between the one-row patterns is inferred.

## Full common-layer pilot and geometry

The full pilot has row sizes 64/1,024/4,096; component counts 1/8/64 for 64-row bodies and 1/8 for the larger bodies; source counts 1 and 64; and zero/one-live AND patterns. It retains the actual existing Boolean Rs64 full prover, public receipt, commitment, shared common layer, universal contraction, opening, grinding and complete verification. Every cell also generates a false-result proof that rejects, and rejects a wrong public receipt and trailing proof byte. No full Cartesian affine expansion is added.

At either source count, the homogeneous nominal denominator is C·R·ceil(N/64) = C·R row-packs, with three u64 ABC words per pack: 24·C·R bytes. Kept packs are zero for the zero-AND pattern and C·R for one-live. These are actual ragged allocated rows, not the padded component/row cube. The control changes committed witness size when going from one to 64 source instances, despite equal one-live packed ABC. Hence full-prover differences are not all local kernel differences.

Actual compact/padded geometry examples:

| Rows per component | C | N | Compact words | PCS table words | Physically written lane words |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 64 | 1 | 1 | 4 | 65,536 | 1,024 |
| 64 | 1 | 64 | 193 | 65,536 | 1,024 |
| 64 | 64 | 1 | 193 | 65,536 | 1,024 |
| 4,096 | 8 | 1 | 1,537 | 65,536 | 2,048 |
| 4,096 | 8 | 64 | 98,305 | 131,072 | 100,352 |

The driver uses the actual production minimum stack and lane constants and checks the proof's final written-lane tag. It reports source/key construction and serialized sizes, source witness generation, primary packing, full prove and verification separately. Stage diagnostics retain common-layer, message/fold/normalization, contraction, commitment and PCS costs. They include the real shared native/bus and transcript work and are not pure per-component Boolean costs.

Full N = 1 retained-AND median milliseconds, showing the observed four-sample range:

| Rows per component | C | Full prove median | Minimum…maximum |
| ---: | ---: | ---: | ---: |
| 64 | 1 | 21.334 | 17.416…27.084 |
| 64 | 8 | 14.489 | 12.553…21.583 |
| 64 | 64 | 24.177 | 22.846…24.973 |
| 1,024 | 1 | 16.114 | 15.333…22.978 |
| 1,024 | 8 | 48.198 | 40.357…51.410 |
| 4,096 | 1 | 24.527 | 20.856…29.183 |
| 4,096 | 8 | 87.385 | 80.504…100.423 |

These small full proofs are PCS-heavy and visibly noisy. In particular, the C = 1 versus C = 8 64-row totals do not define a reliable positive slope. The machine-readable report retains complete-proof marginal differences with their explicit ΔC·R denominator and geometry-change flags; none is presented as a pure row-kernel estimate.

For orientation only, the separate traced N = 1 one-live common-layer diagnostics were 1.952 ms at R = 1,024/C = 1 versus 11.892 ms at C = 8, and 6.905 ms at R = 4,096/C = 1 versus 43.482 ms at C = 8. Those are diagnostic observations with shared transcript/bus work, not unsubscribed wall medians. No catalogue or payload-throughput extrapolation is included.

## Reproduction and evidence

The measured source is `ab9d5b4468a934db7def73d178cf42c48f6e1da0`; the preceding source checkpoint was `1d100a83200bd846e5e63ba028b6cc669afc565c`. The runner verifies every frozen library hash, compiles only the driver, and explicitly terminates/waits for a child on SIGTERM or KeyboardInterrupt, with kill/wait fallback. [Cancellation handling](https://github.com/morgana-gpt/zoltraak/blob/ab9d5b4468a934db7def73d178cf42c48f6e1da0/benchmarks/word-chiplets/zero_pack_run.py#L23-L58).

```
python3 benchmarks/word-chiplets/zero_pack_run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/local-quadratic-native-v1/runtime-manifest.json \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/zero-pack-reproduction \
  --mode pilot
python3 benchmarks/word-chiplets/zero_pack_summarize.py \
  --pilot /home/codex/work/evm-message-proof-artifacts/word-chiplets/zero-pack-reproduction \
  --output /home/codex/work/evm-message-proof-artifacts/word-chiplets/zero-pack-reproduction/summary
```

The 8.46-second bounded pilot passed 24 local cells, 28 full cells, 260 unsubscribed warmup/measured samples, 52 separately traced byte-identical diagnostics and 84 complete-proof controls. No backend rebuild or broader scaling run occurred. Raw proofs and detailed JSON remain outside Git; compact tables, stage summaries, source/runtime hashes and retained-proof hashes are published as reproducible evidence. The earlier admission/math branches are untouched.
