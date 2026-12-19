# Component-local RS64 packing: final v5 native-input experiment

Branch: `experimental-component-native-word-packing`, based on `1228b8f80510bcd8d1844ed3e46c6ee890ccc99a`.

The hot variable-shift common quadratic phase is approximately tied: **55.996 → 56.227 ms**. Whole-proof untraced medians are **164.061 → 165.341 ms**; the median paired old/new ratio is 0.959, observed range [0.889, 1.095], with 3/8 new-path wins. Whole-proof timing is noisy. Sparse fixed cold1/3/8 improves 1.495/1.671/1.723× and variable-cold8 improves 4.207×, using ratios of medians.

This supersedes the shared-layout v3 report, preserved unchanged as [Component-word-packing-v3.md](Component-word-packing-v3.md). The [v2 report](Component-word-packing-v2.md) and historical v2/v3/v4 evidence remain preserved.

## Native witness and timer boundary

Legacy Rs64 packs 64 invocations of one Boolean row. Rs64ComponentWords packs 64 adjacent rows of one invocation and normalizes the six packed row coordinates before tiling. Both retain RS64 arithmetic, common quadratic reduction, universal contraction, tiling and WHIR. Native/bus rows retain their coordinates.

The Words profile has a separate, key-bound source encoding: Boolean tile bits are [x_low6, y, x_high], whole-word source columns across invocations. The old profile receives its native bit planes, [y, x]. Native field-word tiles retain their established form. Logical constraints, counts, statements and witness values match; physical W, headers and proof streams may differ across profiles.

**Owned W and the header are prepared BEFORE the primary timer.** The primary metric is prove_from_native_ms, timing prove_owned. A/B/C affine evaluation, source copies, allocations, filtering, per-witness tables and challenge weights, reductions, contraction, tiling, commitment and PCS are INSIDE. Generation, pack_frames layout materialization, validators, hashes, key compilation and verification are outside. Static key/map plans are warm after the warmup. A reported packing_ms=0 denotes exclusion, not free materialization; native_materialization_ms_excluded records that separately.

The Words ABC path has **no global bit planes and no transpose**. It compiles 64-row maps into whole-word XOR/shift/mask and selector broadcasts. V5 applies each transform across contiguous columns for vectorization, replacing per-invocation interpretation and Vec::get. Raw input copies and packed ABC allocation remain timed.

The generator emits per-invocation frames of 13 words for fixed shifts or 37 for variable shifts. Each native W is materialized separately before timing. **No direct-native-generator savings have been measured or credited.** Separate producer diagnostics do not change the timer boundary.

## Workloads and optimizations

Workers contain four word-aligned modular 64-bit ADD/SHIFT stages. ADD has one linear initial-carry row and 63 nonlinear carry rows; final carry is discarded. Fixed shifts have 64 explicit linear constraints; valid residuals vanish, making this case ADD-dominant. Variable shifts use six checked 64-row conditional blocks and a 64-row amount bound (58 bounds plus six padding rows). Every intermediate is constrained. Workers have no resource ports; a native entry binds a public nonce. This measures synthetic arithmetic, not VM throughput.

Hot/cold pairs share a 128-worker catalogue and total visits: 128/384/1024 concentrated in one worker versus 1/3/8 per worker. Large hot cases have 65,536 visits, 262,144 ADDs and 262,144 shifts. Boundary/skew cases include 1/2/8/63/64/65 visits.

Both formats use Gruen-factored messages P(t)=ell(t)H(t), H quadratic. The first response computes all actual moments; later responses reconstruct the linear moment from the cached actual claim. Nonzero first claims, zero leaves and sparse transitions are handled exactly; serialization is unchanged. Adaptive folding uses the established row kernel for balanced rows and bounded jobs for few/skewed heavy rows. Zero/all-ones broadcast folding uses the **actual sum of mu**, assuming neither unit/base-field sum nor valid witness. Both formats receive this optimization.

## Primary results

Four native/Rayon workers; eight untraced repetitions after one warmup; balanced profile/reference-block order; one active prover. Four separate traced salts use balanced order. The comparison is current candidate_old versus component in the same v5 build; a frozen old runtime is another control. Some edge-pattern cases repeat witnesses across salts.

Values are untraced median milliseconds from native W. Old/new is the ratio of medians, distinct from median paired ratio; wins count paired samples.

| Workload | Across instances + Gruen | Native component words + Gruen | Old/new | New wins |
|---|---:|---:|---:|---:|
| n1 | 28.754 | 22.620 | 1.271× | 7/8 |
| n2 | 18.165 | 14.307 | 1.270× | 5/8 |
| n8 | 13.348 | 17.808 | 0.750× | 4/8 |
| n63 | 20.334 | 15.609 | 1.303× | 6/8 |
| n64 | 19.248 | 15.301 | 1.258× | 5/8 |
| n65 | 19.598 | 17.031 | 1.151× | 4/8 |
| hot128 | 17.793 | 17.180 | 1.036× | 3/8 |
| cold1 | 52.085 | 34.837 | 1.495× | 8/8 |
| hot384 | 17.396 | 18.750 | 0.928× | 4/8 |
| cold3 | 50.180 | 30.023 | 1.671× | 7/8 |
| hot1024 | 21.772 | 17.367 | 1.254× | 5/8 |
| cold8 | 65.209 | 37.857 | 1.723× | 8/8 |
| mixed | 26.337 | 18.618 | 1.415× | 6/8 |
| hot | 63.775 | 62.240 | 1.025× | 5/8 |
| variable-hot1024 | 21.212 | 17.339 | 1.223× | 5/8 |
| variable-cold8 | 225.601 | 53.619 | 4.207× | 8/8 |
| variable-hot | 164.061 | 165.341 | 0.992× | 3/8 |

Fixed hot is **63.775 → 62.240 ms**. Variable hot is **164.061 → 165.341 ms**, with median paired ratio **0.959**, range **[0.889, 1.095]**, and **3/8** wins. This spread does not establish a meaningful hot whole-proof advantage or regression.

## Variable-hot disjoint mean phase budget

These are **means of four separately traced proofs**, not primary medians. Unrounded additive buckets close exactly to the traced totals; both exported closure errors are zero. Display rounding can leave a few microseconds of difference.

| Disjoint phase | Across instances + Gruen | Native component words + Gruen |
|---|---:|---:|
| Source/table preparation: copies, maps, allocation, filtering | 4.960 | 6.710 |
| Initial RS64 message | 22.878 | 24.134 |
| Initial bit-to-field fold | 6.253 | 6.912 |
| Later nonlinear messages | 9.130 | 8.738 |
| Later nonlinear binds | 7.369 | 7.753 |
| Normalization | 8.044 | 6.588 |
| Other common quadratic work | 2.320 | 2.101 |
| Universal contraction and initial tiling | 12.221 | 11.668 |
| Initial commitment | 29.371 | 30.336 |
| PCS opening | 58.855 | 61.816 |
| OOD, other roots and outside-span residual | 4.045 | 3.906 |
| **Traced total** | 165.448 | 170.663 |

Common quadratic subtotal is **55.996 → 56.227 ms**. Later nonlinear messages and binds are comparable. Initial fold is **6.253 → 6.912 ms**, about 0.659 ms apart; initial-message work increases while normalization decreases.

Variable-hot preparation is **4.960 → 6.710 ms**. The native side contains 1.317 ms input copies, 2.771 ms Boolean affine maps, 0.004 ms field maps, 1.698 ms packed allocation, 0.652 ms zero filtering and 0.267 ms setup/other. There is no hidden global bit-plane conversion. Fixed-hot preparation is **1.532 → 1.888 ms**, initial fold **1.009 → 0.945 ms**, and common quadratic **9.011 → 8.347 ms**. Remaining copy/allocation/filter costs are implementation work, not an intrinsic encoding bound.

Historically, v4 native Boolean mapping was **6.718 ms versus 2.771 ms** in v5, and field fold **8.816 versus 6.912 ms**. These separate runs on a variable host are **not controlled before/after timings**. Controlled conclusions use the same v5 run. The **165.448 → 170.663 traced whole means** must not be conflated with **164.061 → 165.341 untraced primary medians**.

## Validation and limits

Final functional gates accept **78 valid** complete proofs, reject **234 actual false witnesses** and **273 malformed controls**. All **312** positive/false streams match their **same-profile v4** anchors byte for byte. Mixed native/Boolean/bus, arbitrary weighted-source, source-layout/off-cube and all **13 actual Cubic** checks pass. The native verifier-only build passed.

The matrix verifies **663** complete proofs and rejects all **663** trailing-byte controls. All 663 streams match prior **same-profile v4** primary/diagnostic anchors. This is **not cross-profile proof equality**. Independent decoding establishes **221 equal logical-witness triples**, with **204 off-cube source points**. There are 221 exact legacy-runtime pairs, 34 cross-profile rejections and 34 legacy cross-runtime acceptances.

Focused units check **308,000 native affine words**, **751,500 ABC integration words**, **2,341,710 field-fold values**, **10,440 native projections**, **448 Gruen coefficients** and **56 bounded-message coefficients**. Column evaluation is checked against the scalar evaluator and original bit-affine forms, including offsets, short/missing columns, dirty destinations and guards. Broadcast folds use arbitrary mu with explicitly nonunit/nonbase sums. Frozen production source hashes match.

Rs64ComponentWords rejects **live Keccak and Mul256**; legacy profiles retain their existing handling. Component-row recursive aggregation is rejected. Programs need **at least six output-row coordinates**. Native Boolean tiles require **at least six local bits and word-aligned local/source offsets**. These synthetic results do not establish VM or recursive-verifier performance.

## Retained evidence

All paths below are under [v5](../benchmarks/component-packing/results/2026-12-19/v5/):

- [Benchmark exports](../benchmarks/component-packing/results/2026-12-19/v5/benchmark/): all 17 medians, paired samples, exact commands/boundaries, hashes and compressed raw reports.
- [Additive mean budgets](../benchmarks/component-packing/results/2026-12-19/v5/phases/additive_mean_budget.json): unrounded means, with every path and per-trace budget alongside.
- [Core gates](../benchmarks/component-packing/results/2026-12-19/v5/core-gates.json), [focused units](../benchmarks/component-packing/results/2026-12-19/v5/unit-gates.json), [source layout](../benchmarks/component-packing/results/2026-12-19/v5/source-layout-gates.json), [Gruen module](../benchmarks/component-packing/results/2026-12-19/v5/gruen-module-gates.json), [policy guards](../benchmarks/component-packing/results/2026-12-19/v5/native-policy-gates.json) and [verifier build](../benchmarks/component-packing/results/2026-12-19/v5/verifier-check.log).
- [Full-proof counts](../benchmarks/component-packing/results/2026-12-19/v5/full-proof/counts.json) and [v4 stream anchors](../benchmarks/component-packing/results/2026-12-19/v5/full-proof/anchor-checks.json), with raw gate records, provenance and child usage.
- [Runtime/source binding](../benchmarks/component-packing/results/2026-12-19/v5/runtime-source-binding.json) and [evidence closure](../benchmarks/component-packing/results/2026-12-19/v5/evidence-closure.json). The runtime directory preserves candidate/control manifests, production patch and all three native source files; the manifest binds 92 libraries. All 228 current production/build inputs match the v5 freeze.

Historical v2/v3/v4 data remain preserved. The live runtime manifest is `/tmp/component-packing/candidate-v5/runtime-manifest.json`. Reusable runners are check_run.py, unit_check_run.py, compare_run.py, analyze_run.py and freeze.py in benchmarks/component-packing; use their recorded native release commands and pinned dependencies.
