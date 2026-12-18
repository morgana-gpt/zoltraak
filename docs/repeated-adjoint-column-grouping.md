# Exact source-column grouping in the repeated adjoint

This is a source review and bounded implementation plan, not an implemented or measured optimization. It applies after the existing local claims and batching weights are fixed, changes only how their exact public adjoint is evaluated, and retains the current closing protocol.

The measured reason to inspect this phase is concrete: the published million-ADD direct adjoint spends 104.17 ms generating weights and 19.14 ms transposing them; its opening remains 224.50 ms. These are separate phase medians, not an additive prediction for a new implementation. See the [paired report](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/benchmarks/word-chiplets/results/2026-12-18-functional-adjoint-comparison/README.md#L48-L70).

## Actual ADD identity

ADD constructs five functionals from the **same original point and RingMap**, with independently sampled input scales α₀,…,α₄. Its one target is formed from the already-bound raw slices. See [claim construction](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/src/word_chiplets/add64.rs#L58-L80). The [image-term conversion](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/src/word_chiplets/protocol.rs#L104-L135) assigns one common outer E-valued family batch β; β remains outside Phi.

For e(t) = eq(r, t), each image-port weight is λᵢ(t) = β·Phi(αᵢ·e(t)). The matched nonoverflowing u64 source has image views [a, b, sum, 0, a + b + sum], with addition here meaning XOR/K addition. This is the [actual component matrix](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/benchmarks/word-chiplets/old_new_add.rs#L114-L136). Its three primary coefficients are exactly:

- qₐ(t) = β·Phi((α₀ + α₄)·e(t)).
- qᵦ(t) = β·Phi((α₁ + α₄)·e(t)).
- qₛ(t) = β·Phi((α₂ + α₄)·e(t)).

This follows from GF(2) additivity of the SAME Phi. The original whole local target is retained. No raw-port target is split, rebound or independently guessed. A common K coefficient k gives k·β·Phi((Σαᵢ)·e(t)); k and β remain outside Phi. Arbitrary unequal K coefficients do not commute with Phi and use the existing fallback.

For this particular source, the exact work count changes from four generated ADD weight sequences to three, and from six source scatter contributions per record to three. This is an operation count, **not a claimed time saving**. Other EVM ADD shapes can have actual carry words, different residual views or further source columns; they require the eligibility checks below and have no blanket three-weight guarantee.

## Complete compatibility key

Group inside one admitted repeated invocation block. That pins its family, family live/padded counts, source record directory and dense interval. The [existing routing](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/src/word_chiplets/repeated_transport.rs#L153-L184) provides these facts. A group must agree on all of the following:

| Field | Required identity |
| --- | --- |
| Source destination | Same physical source column sequence: source offset, visit stride, column and count. Distinct columns may share generated weights only as a separate reuse step. |
| Image interval | Exact first dense address and length, plus the block/family live and padded domain. Equal lengths alone do not suffice. |
| Equality point | Full ordered E-valued point, including length and every fixed high selector. Never truncate to log(live count). |
| Phi | Exact original RingMap, including both challenge stages and its derived coefficients/nibble table. Same family name is insufficient. |
| Outer batch | Same complete E-valued ImageTerm::Additive.scale. It never moves inside Phi. |
| K coefficient | Same common K multiplier retained outside Phi; first implementation groups unit coefficients only. |
| Functional kind | Additive WordFunctional only. Ordinary Point terms, different maps/points/intervals/batches and unsupported coefficients retain the old row stream. |

Only **input_scale** varies and is added. WordFunctional contains point, input_scale, derived 64 coefficients and its original map; [the private fields and constructor](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/src/word_chiplets/bit_bridge.rs#L108-L142) establish the invariant coefficients[j] = map.coefficients[j]·α^(2ʲ). RingMap's [complete state](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/src/word_chiplets/bit_bridge.rs#L24-L35) already has exact equality. Comparing the complete WordFunctional is too strict because it also compares α; comparing only its point or family is too weak.

A minimal public helper can be `WordFunctional::try_add_inputs(&self, other: &Self) -> Option<Self>`. It returns None unless point and original map match exactly. On success it adds input scales AND their 64 derived coefficient arrays, retaining the same point/map. The coefficient update is exact because (α + δ)^(2ʲ) = α^(2ʲ) + δ^(2ʲ). Map nibble tables are independent of α and stay unchanged. Updating only input_scale would leave other functional methods inconsistent. The planner still checks source/interval/batch/K compatibility outside this helper. No new endpoint type or generalized additive map is needed.

## Minimal planner boundary

1. Preserve current map admission and validation of ALL term family/port/domain dimensions before zero or group elision. Preserve zero-visit handling. Do not classify anything using witness values.
2. Keep the original affine-constant pass separate: C = Σᵢ bᵢ·βᵢ·Phi(αᵢ·Σₜ∈Iᵢ eq(rᵢ,t)). Each bᵢ remains outside Phi. Run it once per original row/term, even if that row feeds several grouped columns. The current [mass wrapper](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/src/word_chiplets/repeated_adjoint.rs#L83-L94) and [constant pass](https://github.com/morgana-gpt/zoltraak/blob/1d72ac895474eaa2f3e68de834cc065cee5de43d/src/word_chiplets/repeated_adjoint.rs#L204-L225) already implement this identity. A residual view a + b + sum + c therefore retains c·β·Phi(α₄·interval_mass); it must not be charged three times or replaced by a grouped α.
3. For a compatible per-block unit group, collect the multiset of contributing ORIGINAL term identities for each destination column. Reduce repeated identities with XOR multiplicity, without looking at source values. Reuse one generated sequence for identical combination signatures that feed several columns.
4. Select grouping only when the number of distinct resulting weight-function signatures is STRICTLY smaller than the original number of generated row-weight functions. Otherwise keep the existing row stream for that block/group. This uses the small public description/term identities, not trace data, and prevents a fanout regression. Example: two rows feeding columns {x,z} and {y,z} would otherwise expand two old sequences into three different combinations. Point/general-K/different-kernel cases fall back unchanged; first implementation need not partially split a row containing unsupported coefficients.
5. Use the same 4,096-cell scratch and shared primary output table. For each selected signature, combine its existing inputs with the helper, generate the exact live range once, and scatter to its destination columns. Do not allocate component × max-visits rectangles, replicated matrices, full image weight vectors or new PCS maps. Prepared group metadata depends only on the compact description and existing claims.
6. Return the same primary coefficients and affine constant to the unchanged word closing. Phi is evaluated only on Boolean ADDRESS coefficients; equality of these exact coefficient tables gives the same off-cube multilinear extension. This plan never substitutes Phi(eq(r,z)) for that MLE.

The original local targets, all sampling/grinding, both K lanes of full-E permutation compression and every Keccak input/midpoint/output obligation remain intact. First eligibility can conservatively be restricted to compatible ADD blocks; Keccak/BE, ordinary field/permutation terms and all other shapes retain the existing path.

## Required evidence before adoption

An independent small oracle should compare grouped and original coefficient tables and affine constants for arbitrary E-valued points/scales, both high limbs, odd/nonzero-start intervals, fixed high selectors, repeated/cancelling unit contributions and common nonunit K factors kept outside Phi. It must exercise mismatched map/point/point-length/interval/source-stride/batch/coefficient fallbacks, constant-bearing rows and fanout cases that would increase sequence count.

Then reuse the complete existing production controls and retained streams, including the matched large ADD source, false local/constant/zero-row controls, both permutation lanes and all 75 LE/BE Keccak ports. Every proof byte must remain unchanged. A later paired timing may report generated sequences, scatter counts, prepared-plan size and unchanged 64 KiB scratch separately from the final opening. The row-stream baseline and the isolated fold candidate remain preserved; no speedup is inferred from this review.
