# Component-local RS64 packing experiment

Branch: `experimental-component-word-packing`, based on
`1228b8f80510bcd8d1844ed3e46c6ee890ccc99a`.

## Change under test

`BooleanBackend::Rs64Component` packs 64 adjacent Boolean constraint rows of
one component invocation into the RS64 lanes. Legacy `Rs64` packs 64
invocations of one constraint row. Both use the existing RS64 arithmetic,
quadratic reduction, universal tiling contraction and original WHIR commitment.
The commitment input words must match between profiles for every case.

The new common schedule binds all invocation coordinates, component coordinates,
and the high row coordinates. It then normalizes the six packed low row
coordinates before passing ordinary Boolean operand claims to tiling. Native
constraints and bus products keep their full row coordinates. At equal instance
width this introduces six extra challenge barriers, but the same total counts
of native, Boolean, bus and normalization polynomials; it adds no common-layer
coefficient bytes under the existing zero-grinding degree-2/3 settings. Recursive
aggregation with the new backend is explicitly rejected in this prototype.
Programs need at least six output-row coordinates.

The component-local path skips materialization of the legacy Boolean ABC row
tables. It evaluates affine Boolean maps in 64-row by 64-invocation scratch
blocks and writes the final packed words after a local 64-by-64 transpose.
There is no full-table conversion pass or retained duplicate Boolean ABC layout.
The source-column scatter remains shared with the native/bus/Keccak and universal
contraction paths. Completely zero ABC row groups are elided, as completely
zero rows are in the reference.

Component-local packing creates fewer, longer rows. The candidate opts into
bounded 2,048-entry immutable message jobs (at most 128 KiB scratch) and separate
bind jobs for long rows. Other profiles retain their original scheduling.

## Workloads and measurement

Synthetic workers contain four word-aligned modular 64-bit ADD/SHIFT stages.
An ADD has one linear initial-carry constraint and 63 nonlinear carry
recurrences; the final carry is discarded. Fixed shifts have 64 explicit linear
constraints. Valid fixed-shift residuals vanish, so this case mostly measures
ADD arithmetic. The additional variable-shift workload uses six checked
64-row conditional-shift blocks per shift and a 64-row bounded-amount block.
It authenticates every intermediate; it does not trust host computation.
Workers have no resource ports. A separate native entry binds a public nonce.
These are synthetic arithmetic proofs, not a complete VM execution benchmark.

Hot/cold pairs use the same 128-worker source catalogue and total visit count:
128/384/1024 visits concentrated in one worker versus 1/3/8 visits in each
worker. The large hot case has 65,536 visits (262,144 ADDs plus 262,144 shifts).
Additional cases cover 1, 2, 8, 63, 64, 65 visits, skewed populations and row tails.

Within one build, only the Boolean backend changes. Physical primary words,
source and frame hashes are checked. Low-population logical invocation cubes
can shrink because the new backend no longer requires six invocation bits.
End-to-end time includes primary packing and proof construction, with witness
generation, key compilation and proof verification outside that timer.

## Correctness

The prover and verifier build in native release mode; the verifier also builds
with default features disabled. The new profile passes the seven existing
RS64 integration tests after substituting the profile, including ragged counts
through 9,000, corrupted gates, public values and Keccak. A separate full-proof
gate passes 24 mixed native/Boolean/call-bus checks across 1/3/65 calls.
Independent scalar kernel oracles check 11,700 directly constructed operand
words, 512 direct normalization lanes, 299,688 blocked-fold field values and
56 blocked cubic-message coefficients across 14 folded states. They cover dirty
padding, zero counts, row tails and the 2,048/4,096-instance boundaries.

The final synthetic gate spans 13 cases: 78 valid complete proofs accepted,
234 false-witness proofs rejected, 273 malformed-input controls rejected,
104 exact reference/current legacy stream pairs and 104 primary-word-equal
triples. Cross-profile verification rejects all 26 mismatches. All 312 valid
and false streams also exactly match the initial conversion prototype, checking
that direct construction and scheduling preserve the prover computation.

Compact gate commands/hashes/logs are in
`benchmarks/component-packing/results/2026-12-19/`.

## Results

Four workers; eight untraced timed executions after a warmup, alternating
profile order. Both profiles use the same final native build. Every proof is
verified. Three additional traced salts per key workload provide phase timings;
traced and untraced proof bytes match.

The experiment supports this packing change for sparse populations: fixed
ADD/shift cold cases improve **1.51–2.08× overall**, the nonlinear variable-shift
cold case improves **4.14×**, and the mixed case improves **1.38×**.

The fully hot fixed case is approximately tied overall (4/8 paired wins, median
paired speedup 0.998). Fully hot variable shifts regress by about **10%** (2/8
wins). The common quadratic phase is slower in both hot cases. Total timings
have substantial spread, and PCS transcript/grinding work varies between
profiles; phase cuts are necessary to interpret the result.

| Workload | Across instances (ms) | Within component (ms) | Old/new |
|---|---:|---:|---:|
| n1 | 29.499 | 8.702 | 3.390× |
| n2 | 21.291 | 22.256 | 0.957× |
| n8 | 18.578 | 21.872 | 0.849× |
| n63 | 20.369 | 19.893 | 1.024× |
| n64 | 20.482 | 19.145 | 1.070× |
| n65 | 24.130 | 22.640 | 1.066× |
| hot128 | 24.381 | 19.434 | 1.255× |
| cold1 | 57.754 | 38.258 | 1.510× |
| hot384 | 18.290 | 18.227 | 1.003× |
| cold3 | 58.414 | 30.841 | 1.894× |
| hot1024 | 25.345 | 17.173 | 1.476× |
| cold8 | 66.464 | 31.887 | 2.084× |
| mixed | 31.308 | 22.610 | 1.385× |
| hot | 81.915 | 80.184 | 1.022× |
| variable-hot1024 | 22.359 | 18.466 | 1.211× |
| variable-cold8 | 237.572 | 57.350 | 4.142× |
| variable-hot | 183.237 | 201.868 | 0.908× |

The fixed `hot` and `variable-hot` cases each populate one of the 128 workers
with 65,536 visits: 262,144 ADDs and 262,144 shifts. `cold1/3/8` means 128 workers
with 1/3/8 visits each. Boundary cases have a large fixed PCS/catalogue cost
relative to their arithmetic. Eight salts do not imply eight distinct witnesses
for every edge-pattern case.

### Equivalent phase boundaries

The common quadratic span includes RS64 messages, field folds, common cubic
rounds, normalization and native/bus processing. Affine maps live in the scatter
span in both profiles, including the candidate's local scratch transposes.
`Maps + common` sums both spans within each traced invocation before taking
the median. `Remaining IOP` is outer packing/proving minus the disjoint initial
commitment and PCS-opening root spans, calculated per trace before taking its
median. These diagnostic cuts are separate from the untraced primary timings.

| Workload | Common quadratic old/new (ms) | Maps + common old/new (ms) | Remaining IOP old/new (ms) |
|---|---:|---:|---:|
| cold1 | 19.838 / 0.726 | 30.480 / 4.093 | 45.464 / 13.752 |
| cold3 | 18.869 / 0.713 | 27.621 / 4.023 | 41.531 / 14.056 |
| cold8 | 17.083 / 0.875 | 25.841 / 4.246 | 39.146 / 12.732 |
| mixed | 5.209 / 0.864 | 7.373 / 1.803 | 13.107 / 6.086 |
| hot | 9.888 / 14.027 | 11.007 / 19.733 | 20.802 / 28.511 |
| variable-cold8 | 151.383 / 2.927 | 188.413 / 14.102 | 226.508 / 37.010 |
| variable-hot | 72.399 / 77.238 | 78.058 / 92.141 | 98.405 / 112.677 |

In the hot fixed case, map/scatter costs 1.119 → 5.706 ms and common costs
9.888 → 14.027 ms. Boolean binds are comparable (0.822 → 0.811 ms); initial
RS64 field folds cost 0.742 → 2.003 ms. In the hot variable case, map/scatter
costs 4.871 → 16.871 ms and common costs 72.399 → 77.238 ms. The hot cost
therefore remains after removing full-table conversion and correcting coarse
bind scheduling. These individual medians should not be summed as exact totals.

The candidate also constructs longer instance-weight vectors: at Y=16,A=9,
its Boolean axes have 65,536 and 8 entries versus 1,024 and 512 in the reference.
The traces identify the stages that cost time; they do not by themselves
establish a hardware cause. A useful next optimization is batching more affine
XOR work per cache block, retaining the local transposes and direct final writes.
Long instance-weight and field-fold handling also merit attention.

### Occupancy

| Workload | Retained old RS64 packs | Retained component RS64 packs |
|---|---:|---:|
| cold1 | 22,456 | 512 |
| cold3 | 29,624 | 1,536 |
| cold8 | 32,254 | 4,096 |
| mixed | 7,589 | 4,096 |
| hot | 258,048 | 262,144 |
| variable-cold8 | 228,864 | 28,672 |
| variable-hot | 1,830,912 | 1,835,008 |

These are independent untimed counts after the runtime's whole-row or whole
row-group zero filtering. They differ from counts of individually nonzero packs.
Fully hot fixed ADDs process 64/63 = 1.01587 times as many packs because each
64-row ADD block has 63 nonlinear carry rows. Valid fixed-shift residual groups
disappear. Packing inside a component removes the empty instance-lane factor
for cold components. The common logical invocation cube can also shrink below
six bits, reducing native/bus overhead; physical commitment words still match.

### Evidence and reproduction

`benchmarks/component-packing/results/2026-12-19/` contains build/source binding,
protocol/kernel gates, compressed raw gate records and benchmark evidence under
`benchmark/`, paired samples, timing ranges, phase medians and artifact audits.
The final matrix has 17 cases, 408 timed proofs, 51 warmups and 99 diagnostic
replays. All 558 proofs verify and all 558 trailing-byte controls reject. All
186 complete legacy stream pairs and primary-word triples match; all 34
cross-profile checks reject. The previous frozen runtime is a byte oracle;
primary speed comparisons use two profiles within the final runtime.

The reusable runners are `check_run.py`, `unit_check_run.py`, `compare_run.py`
and `freeze.py` in `benchmarks/component-packing/`. They take explicit frozen
runtime manifests and fresh output directories. Build through
`tools/evm-message-proof/Cargo.toml`, using the original pinned dependencies,
`--offline --locked --release --features experimental-word-chiplets`,
`--bin word-transport-proof --message-format=json`, and
`RUSTFLAGS='-C target-cpu=native'`. The manifests record exact commands, compiler,
libraries and source hashes. Recursive aggregation is unsupported for the new
profile; the constructor rejects it explicitly.

The sparse-population result supports testing this profile on real heterogeneous
components. The hot regression still needs work before replacing the reference.

