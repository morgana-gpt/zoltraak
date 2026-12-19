# Original single-tiling Rs64: 4/24-worker proof control

The same saved witnesses prove in **3.277 s at 4 workers** and **1.633 s at
24 workers**, a **2.01× wall-time speedup**. This is the complete historical
pilot: block 18,884,864, 30 transactions and 4,266,500 charged gas. It is a
thread-scaling control, not the selected larger Ethproofs block.

Each mode uses the same frozen runtime, source, verification key, continuous
allocator stream and actual witnesses. Modes run serially, first 4 then 24.
Each has one warmup, three untraced measured repetitions and one separate
traced diagnostic. All proofs verify. Proof/header/statement/claim/geometry
artifacts match byte for byte across worker counts, and proof SHA256
`5d0a07546b562ee76a70efe2e203f55383c40611262a59a509d34e0d6b9a30ab`
also matches the previously independently outer-checked historical pilot.

## Primary measurements

Medians of three untraced repetitions, in milliseconds:

| Phase | 4 workers | 24 workers | Wall speedup |
| --- | ---: | ---: | ---: |
| Pack | 91.080 | 48.635 | 1.87× |
| Prove after pack | 3,185.449 | 1,577.969 | 2.02× |
| Pack + prove, measured together | 3,276.534 | 1,633.348 | 2.01× |
| Verify, separate | 199.969 | 205.473 | 0.97× |

Phase medians are independent and must not be added. The measured pack/prove
interval excludes witness generation, source compilation, witness validation,
geometry scanning, key construction, verification and artifact output. Native
cryptographic checks remain outside it. Both modes reuse existing witnesses;
there is no EVM replay or witness-generation optimization in this experiment.

Pack + prove uses median process CPU time **10.769 s** at 4 workers and
**18.501 s** at 24 workers. Median per-sample CPU/wall ratios are **3.29** and
**11.52**, respectively. Thus the faster run spends about **1.72×** as much
process CPU. Native, Rayon and OMP worker settings match the requested mode;
these are pool settings, not a claim about total OS thread count. Effective
native/Rayon sizes are checked and CPU affinity is recorded in provenance.

The corresponding observed proof-only rates are **1.30M** and **2.61M gas/s**
for this particular payload. They are neither end-to-end rates nor forecasts
for a different opcode/storage mix. The fixed mode order leaves cache and
host-scheduling effects uncontrolled.

## Separate traced IOP accounting

One diagnostic per mode, in milliseconds; these are not primary medians:

| Diagnostic stage | 4 workers | 24 workers |
| --- | ---: | ---: |
| Prove after pack, whole traced interval | 3,194.298 | 1,534.030 |
| Commitment | 392.809 | 98.603 |
| PCS opening | 596.586 | 286.568 |
| Inclusive IOP: same interval minus commitment and PCS | 2,204.903 | 1,148.859 |
| Common quadratic layer, included in IOP | 1,213.441 | 494.549 |
| Initial tiling, included in IOP | 289.549 | 183.250 |

The full nonoverlapping roots, scatter/maps, OOD and unspanned residual are
recorded in `diagnostic-budgets.json`. Nested stages must not be added to
their parents. No diagnostic duration is subtracted from an untraced median.

## Padding and coverage

Both modes have exactly the same **8,853,107 retained Boolean row packs**,
**557,623,264 live lanes** and **8,975,584 padding lanes**. Lane utilization is
**98.416%**; padding occupies **1.584%** of retained Boolean lane capacity.
The 31 components visited at most four times occupy **0.241%** of retained
Boolean pack capacity. The 123 visited fewer than 64 times occupy **0.950%**.
The [existing component CSV](../message-aggregate-all30-v1/components.csv)
describes the same workload and fixed source.

This supports keeping chiplets parked while the larger block is prepared.
Capacity shares are not a measured padding-removal speedup. The comparison
adds no execution, fork or full-block coverage beyond the historical pilot;
its two ECRECOVER obligations remain outside RCS proof timing.

`samples.json`, `comparison.json`, `summary.json` and `provenance.json` retain
the measurements, exact source/input pins, commands' source version and
process outcomes. Driver compilation and both proof processes exited zero
and were reaped. No process remains running from this experiment.
