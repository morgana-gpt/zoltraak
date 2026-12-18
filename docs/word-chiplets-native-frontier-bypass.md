# Native point claims can enter T2 directly

This is a proposed new staged mode. The published packed-frontier mode and proof format stay available. No implementation or performance result is claimed in this note.

## Existing boundary

Current FieldMul and paired permutation families return ordinary Rank1Term evaluations with separately known scalar targets. Boolean families return additive WordFunctional claims with their own known scalar targets. The current staged path combines both kinds in one extra frontier, even though an ordinary point is already a valid T2 input. The [family dispatch](https://github.com/morgana-gpt/zoltraak/blob/196acb00400b82918b10c7717413be398cbc4d92/src/word_chiplets/protocol.rs#L90-L149) makes that distinction explicit, and [secondary_at](https://github.com/morgana-gpt/zoltraak/blob/196acb00400b82918b10c7717413be398cbc4d92/src/word_chiplets/staged.rs#L154-L183) already accepts different points for different terms.

A future local family may return both kinds. Its single aggregate target cannot be split by inspecting its terms. Such a family must expose two independently bound scalar targets, or retain its existing combined frontier. This constraint also applies to public helper APIs.

## Proposed terminal interface

Use a bundle with two targeted parts:

```text
TargetedPoints { terms: Vec<Rank1Term>, target: E }
TargetedRing { terms: Vec<AdditiveTerm>, target: E }
TerminalClaims { native: TargetedPoints, ring: TargetedRing }
```

An AdditiveTerm contains the explicit chiplet id, port index, outer scale and WordFunctional. Repeated port indices remain legal. Empty parts have target zero. Both targets come from the local protocol's fixed terminal claims; they are not prover-supplied unbound subdivisions. For the current families the whole family is native or ring, so the split introduces no additional terminal values. Native paired-E permutation terms retain both K lanes and the complete E-valued target.

The program key binds a new domain marker, for example `ZoltraaK.word-staged-native-bypass.v1`, before W is committed. A verifier never falls back to the previous staged format. The existing `with_staged_opening` entry point and its retained proof streams remain unchanged; a separate opt-in constructor selects the candidate.

## Transcript and target schedule

1. Commit W and perform its existing OOD stage. Sample any full-E permutation challenges only after that commitment. Complete the existing local family protocols with their unchanged challenges and checks.
2. After all family claims are fixed, sample the existing independent family weights β_f. Construct R = Σ ring_f β_f target_f and N = Σ native_f β_f target_f, and scale the corresponding terms. Classification is public and part of family dispatch.
3. Run the packed extra frontier on ring terms only, starting from R. At its random terminal point r, send one raw D-port value v_p for each distinct ring port. Verify the terminal relation against the ring coefficient evaluated at r. Bind all those values before any transport weights.
4. Sample fresh independent ρ_p for the ring values and one fresh ξ for the already fixed native aggregate, if present. Start T2 from L = Σ_p ρ_p v_p + ξ N. Its ordinary term list is `(port p, point r, scale ρ_p)` for ring ports, together with each native Rank1Term scaled by ξ. Native terms keep their original distinct points.
5. Run the existing implicit T2, exact matrix, implicit T1 and ordinary PCS closure with their unchanged selectors and affine constant subtraction. No new intermediate commitment or unbound producer is introduced.

The ξ batch is sampled after the ring terminal values, so a prover cannot adapt a ring terminal-value error to cancel a native aggregate error in T2. The original β_f batching still independently binds each local family target. An implementation may uniformly sample ξ even when native is empty, but must specify one deterministic public rule and mirror it exactly.

When ring is empty, require R = 0 and skip every frontier round and terminal port value. Pure native programs enter T2 immediately. When native is empty, require N = 0 and omit its contribution. If all parts are empty, preserve the existing authenticated empty-program behavior. No meaningless scalar-division check is needed.

## Prover work, verifier work and controls

The candidate removes frontier coefficient construction, packed slice projection, half-field binding and later frontier folds for native-only ports. In mixed programs those native values are still consumed once by the ordinary T2 kernel. The additive frontier retains the current packed implementation. This does not share native operation rounds with the ring-switch quadratic or remove T2/M/T1.

A port used by both kinds must be read by both required reductions; it is not removed merely because its index also appears in the native list. Exact active-prefix masks, short-point high zero selectors, nonunit K coefficients, affine constants and repeated query ports remain unchanged. T2 accepts distinct points and combines pieces against the same globally folded data after fixed-address siblings overlap.

This adds no O(N) hint. Its scalar interface is bounded by local terminal ports, but online verification still traverses public tiling and matrix descriptors. Neither this interface nor the existing equality sharing establishes logarithmic verification for arbitrary public plans.

Before timing, complete checks should cover native-only FieldMul, paired-E permutation with empty/unequal sides and public boundaries, ring-only Add/And, mixed native/ring families with unequal counts, repeated ring ports, N = 0/1/63/64/65, and a deliberately mixed local family whose split targets are unavailable (must reject or retain the old combined mode). Generate false native claims and false ring claims independently; include a cancellation attempt across the two parts, changed mode/key and trailing-byte controls. Proof bytes intentionally differ from the old staged mode because the keyed schedule differs; native and ring local subprotocols retain their unchanged scope/security.
