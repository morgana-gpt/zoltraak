# Component-local RS64 packing: final phase breakdown and audit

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
tables. Cold inputs use 64-row by 64-visit scratch. Hot inputs batch up to 4,096 visits
with 32 KiB scratch per operand, contiguous XORs and local 64-by-64 transposes
that write final packed words.
There is no full-table conversion pass or retained duplicate Boolean ABC layout.
The source-column scatter remains shared with the native/bus/Keccak and universal
contraction paths. Completely zero ABC row groups are elided, as completely
zero rows are in the reference.

Component-local packing creates fewer, longer rows. Both Boolean paths now
use Gruen-factored messages in bounded 2,048-entry jobs. The component path
gives long rows separate bind jobs. Generic weights and sparse component states
retain the existing exact reducer.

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

## Audit changes and fairness

This is frozen v3, including the requested Gruen optimization in **both** the
across-instance and component-local RS64 paths. The [pre-audit v2 report](Component-word-packing-v2.md)
and its data are preserved. Primary comparisons below use two profiles within
the same final native build; the frozen v2 runtime is an additional control.

Gruen factors the public weight so `P(t) = ell(t) H(t)`, with quadratic `H`.
The first actual response computes all three residual moments. Later responses
use the constant/quadratic moments and the cached actual claim to reconstruct
the linear moment. Zero leaves and sparse component states have exact fallbacks.
All four original coefficients are expanded before unchanged serialization.
The strict first response preserves unsatisfied-witness proof streams too.

In the same final run, the hot variable-shift reference's later nonlinear
messages average **22.414 ms without Gruen → 8.343 ms with Gruen**. The new path
is **7.999 ms**. Thirteen actual Cubic module tests check every coefficient/state
against independent convolution, including nonzero claims, zero leaves, sparse
transitions and bind without a preceding message.

The initial bit-to-field fold wrapper was unnecessarily splitting balanced rows.
It now uses the established row kernel and worker-local allocation when rows
can occupy the workers; few or skewed heavy rows retain blocked dispatch.
The independent scalar oracle covers both branches. GFNI-column and padded
lookup alternatives were also tried in isolated tests; inconsistent/slower
results did not justify installing them.

The new affine builder batches up to 4,096 visits, amortizing row/column lookups
while retaining bounded scratch and local transposes. It still allocates output
buffers and retains source columns for the universal contraction. These costs
are measured explicitly below.

## Primary results

Four workers; eight untraced timed runs after a warmup, balanced profile order.
Generation, validation, hashes, key compilation and verification are outside the
proof timer; primary packing and the entire proof are inside. Four separate
traced salts per case balance both profile and reference-block order. Every
primary and diagnostic stream matches its v2 anchor. Milliseconds below are
untraced medians; old/new is their ratio. Ranges and paired samples are archived.

| Workload | Across instances + Gruen | Within component + Gruen | Old/new |
|---|---:|---:|---:|
| n1 | 30.412 | 9.725 | 3.127× |
| n2 | 21.601 | 19.268 | 1.121× |
| n8 | 18.592 | 18.010 | 1.032× |
| n63 | 20.665 | 14.490 | 1.426× |
| n64 | 21.497 | 22.400 | 0.960× |
| n65 | 20.311 | 17.509 | 1.160× |
| hot128 | 17.485 | 17.654 | 0.990× |
| cold1 | 53.044 | 38.414 | 1.381× |
| hot384 | 17.174 | 19.008 | 0.904× |
| cold3 | 59.360 | 30.020 | 1.977× |
| hot1024 | 23.866 | 22.102 | 1.080× |
| cold8 | 70.855 | 36.447 | 1.944× |
| mixed | 34.919 | 19.451 | 1.795× |
| hot | 59.919 | 70.911 | 0.845× |
| variable-hot1024 | 21.297 | 16.537 | 1.288× |
| variable-cold8 | 221.780 | 57.731 | 3.842× |
| variable-hot | 163.094 | 189.693 | 0.860× |

Sparse fixed cases improve 1.38–1.98×, variable-cold8 improves 3.84× and mixed
improves 1.80×; each of these comparisons wins all eight pairs. Fully hot variable
shifts regress 16.3% in primary total time and lose all eight pairs. Fixed hot
primary totals also regress, but the separately traced totals reverse direction:
75.923 → 62.373 ms mean, versus 59.919 → 70.911 ms primary median. The fixed-hot
whole-proof conclusion is noisy; these different measurements must not be
combined. Eight salts do not imply distinct witnesses for every edge-pattern case.

## Hot variable-shift additive phase breakdown

Mean milliseconds across four traced proofs; every bucket is disjoint and the
unrounded columns close exactly to traced outer mean. These means are separate
from the untraced primary medians above. Both columns include Gruen.

| Phase | Across instances + Gruen | Within component + Gruen |
|---|---:|---:|
| Primary packing | 7.343 | 6.668 |
| Source scatter + affine maps | 4.096 | 11.669 |
| Initial RS64 message | 20.476 | 23.198 |
| Initial bit-to-field fold | 5.256 | 6.484 |
| Later nonlinear messages | 8.343 | 7.999 |
| Later nonlinear binds | 7.177 | 7.439 |
| Normalization | 6.650 | 6.733 |
| Other common-layer work | 2.447 | 3.740 |
| Universal contraction + tiling | 10.618 | 11.873 |
| Initial commitment | 25.330 | 29.065 |
| PCS opening | 54.602 | 62.146 |
| OOD, other roots and residual | 3.523 | 3.039 |
| **Traced total** | **155.864** | **180.052** |

The initial fold difference is now **5.256 → 6.484 ms**. Later nonlinear messages
and binds are comparable. The larger remaining hot IOP difference is map/scatter:
**4.096 → 11.669 ms**. The new path spends 1.226 ms in source scatter,
0.003 ms in native affine maps, **3.689 ms in packed-buffer allocation**,
**6.026 ms in affine XOR/local transpose**, 0.656 ms in zero filtering and the
remaining bookkeeping. The reference spends 2.902 ms in affine maps plus
1.134 ms in source scatter. Allocation and the retained source-layout bridge
remain implementation targets; these timings are not an intrinsic encoding bound.

The same-invocation IOP cut, excluding initial commitment and PCS opening,
is **75.931 → 88.841 ms** for hot variable shifts. Map + common work explains
almost all of that increase (54.446 → 67.261 ms). For fixed hot, the IOP cut
improves **24.441 → 19.666 ms**, and common work improves **10.412 → 9.170 ms**.
Full-prover results include different profile/transcript PCS work and considerable
spread, so a total-time difference cannot be assigned to nonlinear folding alone.

## Producer layout and witness-generation scope

The synthetic producer already emits natural per-invocation word frames:
13 words for fixed shifts and 37 for variable shifts. Both profiles then use
`pack_frames` to write the same across-instance commitment layout and scatter
source columns for contraction. The experiment therefore does not measure an
advantage from a producer that writes directly into a different commitment layout.

Four separate hot variable-shift producer samples give roughly 12–14 ms frame
generation, 6–8 ms packing and 2.5–3.5 ms optional flat collection. The generator
is identical between profiles, and the optional collector is outside actual
primary proving. No backend-specific witness-generation saving is credited.
A producer-direct path could remove some bridge work; its performance has not
been measured here. The audit is `benchmarks/component-packing/table-layout-audit.txt`.

## Final validation and evidence

The final full gate accepts 78 valid proofs, rejects 234 actual false witnesses
and 273 malformed controls, and preserves all 312 v2 streams byte for byte.
Mixed native/Boolean/bus checks (24), seven adapted RS64 tests including Keccak,
and all 13 Cubic tests pass. Independent focused checks cover 751,500 affine
output words, 693,840 field-fold values, 448 Gruen coefficients and 56 bounded
message coefficients. The verifier-only build passed; later changes are prover-only.

The final matrix verifies 663 complete proofs and rejects all 663 trailing-byte
controls. All 663 primary/diagnostic streams match v2 anchors, including source,
statement, header, frames and commitment words. There are 221 exact old-runtime
pairs, 34 cross-profile rejections and 204 validated producer diagnostics.
Frozen artifacts, source/proof hashes and clean child exits were audited.

Evidence is under `benchmarks/component-packing/results/2026-12-19/v3/`:
`benchmark/` contains primary medians/ranges, paired samples, producer diagnostics
and compressed raw reports; `phases/` contains all 17 cases, every path, per-trace
budgets and additive mean tables. Exact commands, compiler/flags, sources and
all 92 runtime libraries are bound in the manifests. Previous data and isolated
fold experiments remain under `v2/`.

Reusable runners are `check_run.py`, `unit_check_run.py`, `compare_run.py`,
`analyze_run.py`, `fold_audit_run.py` and `freeze.py` in `benchmarks/component-packing/`.
Build through `tools/evm-message-proof/Cargo.toml` using the recorded native
release Cargo command and pinned dependencies. Recursive aggregation remains
unsupported for the new profile and is explicitly rejected.
