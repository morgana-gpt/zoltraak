# Boolean R1CS in RS64 and Flock

The portable RS64 prover already implements the main first-round packing
ideas from Flock. The clearest gap is the extra pass between folding and
computing the next message. Three local attempts to combine these passes
gave no consistent win on the two block shapes. **Keep the current
implementation on this CPU.** The next useful measurement is a separate
timer for the Boolean contribution to the shared rounds.

This comparison covers Flock’s Reed–Solomon zerocheck in the version
credited by the [Zoltraak kernel](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/rs64/gfni.rs#L1-L11).
It does not assume every Flock proving mode runs that zerocheck.

## First round

- **64 points and grouped weights are covered.** Flock groups its seven
  inner pack bits into [eight shifts and sixteen conversion lookups](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck/univariate_skip_optimized.rs#L6-L31).
  Zoltraak uses [six low coordinates](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/rs64.rs#L1-L17)
  and its own [eight by sixteen basis](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/rs64.rs#L120-L137).
  Its [portable kernel](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/rs64.rs#L259-L353) works
  across 64 bit slices at a time, reduces shifted products, converts by
  table and extends the linear term once. A constant operand can move a
  whole product into that linear term while preserving any residual.
- **The C shortcut is specific to the claim being proved.** Flock’s
  [optimized circuit form](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/r1cs.rs#L1-L14) uses an identity C matrix.
  It [sends AB and C separately](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L759-L798) and carries
  [only A and B](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck/multilinear.rs#L1-L8) through the tail.
  Its [optional C accumulator for the opening](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L645-L652)
  can save a later pass. Here the [combined first message](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L116-L164)
  leads to three folded operands. The [final normalization](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L429-L452)
  uses weights sampled after the common rounds. Dropping C or reusing
  the initial weights would change what the existing verifier expects.
- **The SIMD implementations differ.** Flock has [NEON, AVX-512 GFNI,
  narrower GFNI and portable dispatch](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck/univariate_skip_optimized/kernels.rs#L111-L188).
  It also has [AVX-512 carryless multiplication](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck/multilinear.rs#L43-L52)
  for the tail. Our [runtime dispatch](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/rs64.rs#L245-L257)
  can select [two AVX2 vectors using GFNI](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/rs64/gfni.rs#L41-L71).
  That path extends all three operands and multiplies the residual by
  its byte weight. The EPYC 7443P exposed AVX2 and carryless multiplication
  but neither GFNI nor AVX-512. The block results exercised our portable
  path. The other kernels have no timing result here.

## Later rounds

Flock’s [multi-run path](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L823-L836) uses [live intervals](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck/multilinear.rs#L1168-L1186)
to avoid padding, [switching back to dense indexing](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L1142-L1169)
as the domain shrinks. Zoltraak [drops all-zero groups](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L104-L113)
and retains original indices and ragged lengths. It [materializes the next
axis](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/cubic.rs#L90-L107) only after the current one
collapses. That can still fill gaps between active component indices.
The [byte buckets and constant-column shortcut](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/rs64.rs#L408-L442)
apply to final normalization.

Flock combines the [initial fold with the first multilinear message](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L1018-L1032)
and combines [later folds and messages](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L1173-L1223)
when the domain is large enough. Its [compact rounds and two-round
lookahead](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L837-L871) require a dense effective single run,
AArch64 AES and minimum sizes. The [four-to-one tail](https://github.com/succinctlabs/flock/blob/d5050a6baaccec3270c0609dd74c9f8d75dd5f24/crates/flock-core/src/zerocheck.rs#L1081-L1099)
is gated by that same selection. Zoltraak’s [fold and message passes](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/cubic.rs#L39-L89)
are separate. Its [challenge schedule](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L309-L365)
also serves native rows, bus products and Keccak. Work can be rearranged
locally if it leaves the public messages and their order unchanged.

## What the block timers cover

The [default prover samples](rs64-replay.csv) come from the [paired replay](prover-workspace.md#paired-prover-measurements).
Times are in seconds in the CSV. For each block discard trial 0 and take
the median of six samples. The sum and percentage columns use sums and
ratios within each trial before taking medians.

| Block | Gas used | Prover Mgas/s | Projection ms | Normalization ms | Both ms | Both / prover | Common layer ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 3.998 | 106.0 | 65.7 | 174.4 | 6.93% | 550.6 |
| 24,697,070 | 17,435,221 | 3.675 | 206.9 | 188.2 | 396.3 | 8.09% | 1,157.3 |

[Projection](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L389-L408) includes the first
message and initial fold. It excludes the preceding gathering of columns.
[Normalization](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L434-L453) includes the
low-coordinate product reduction. The common layer also contains bus
preparation, including its [upper product tree](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L279-L296),
and [mixed Keccak rounds](https://github.com/morgana-gpt/zoltraak/blob/9ba1cb5ab1d1a399975c42cda2239d618ff95070/src/verifier/prover/layer.rs#L409-L421).
Neither the two named timers nor the entire common layer measure the
cost of Boolean R1CS alone.

## Local fusion experiments

These are kernel timings on **synthetic values**, in milliseconds. I used
the component counts and Boolean widths from each block, rounding each
width up to groups of 64. The two shapes had 28,954,070 and 65,841,837
group instances before pruning. Inputs to the initial fold used generated
A and B words with C equal to their bitwise AND. Later rounds used
deterministic field triples. Twelve workers were pinned to physical cores
12–23. Each experiment has a fresh control, one warm-up per variant and
six measured runs per variant in alternating order. [All samples](rs64-experiments.csv)
include warm-ups at indices 0 and 1. Some compilation and testing overlapped parts of the
experiment.

| Experiment | 25,229,957 shape, separate → fused | 24,697,070 shape, separate → fused |
| --- | ---: | ---: |
| Initial fold plus first message | 158.55 → 163.02 | 265.85 → 260.97 |
| Later instance rounds, in place per row | 115.21 → 127.27 | 255.64 → 266.75 |
| Later rounds, long rows split at 4,096 triples with fresh output buffers | 118.78 → 149.37 | 250.86 → 331.20 |

Every variant matched the control’s message coefficients. The initial
fold changed direction between shapes. Both later-round variants cost
more on both shapes. The split version also paid for fresh allocations,
unlike Flock’s reusable scratch. These results apply to the tested
implementations only. The temporary prototypes have no published source
and were excluded from the production prover.
