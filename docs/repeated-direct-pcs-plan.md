# Repeated-map direct dense PCS route

Source-only feasibility plan, 18 December 2026. Task branch is based on integration c7d1865a60c506b88f20bc9905af337a88a29d97, whose production is identical to checked grouped runtime 376a3ce902e8df2a223516717d11df25ca85b7fc. Existing word_opening.rs and protocol.rs are byte-identical to already published c0fbc098702865fff85535ca544471ce74d128e6, cited below. No protocol implementation, build, proof or timing is included. Signing-plan implementation remains parked.

## Feasibility and the precise boundary

The pinned PCS already exposes [open_dense_linear_whir_stacked](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/pcs/src/stack_open.rs#L187-L220). Its actual inputs are shared ProverState, log_n, owned committed K stack and ProverData, derived WhirConfig, owned Vec<F128> coefficients, F128 target and existing OOD claim. It directly proves the already-bound linear relation using the identity basis and recursive WHIR. It does not need FactoredPullback, a new coefficient commitment or a preliminary full-stack product sumcheck. The fork revision is already pinned in both [Cargo roots](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/tools/evm-message-proof/Cargo.toml#L16-L24); no dependency extension is necessary.

The current obstacle is wrapper shape: [finish_identity_profiled → finish_direct_profiled](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/word_chiplets/word_opening.rs#L291-L368) insists on FactoredPullback only to obtain/validate factored geometry and report counters. In its identity branch, point/additive vectors are empty and actual PCS input is only the dense prefix, target and OOD. A coefficient-only wrapper can derive its geometry from word_count and the PCS config. Fabricating a dyadic descriptor would add unrelated work and obscure the repeated-map experiment.

Current repeated mode computes the exact repeated adjoint then calls [finish_profiled](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/word_chiplets/protocol.rs#L783-L831). That method allocates two E tables on the next power-of-two primary domain, performs [all preliminary product rounds](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/word_chiplets/word_opening.rs#L433-L484), and only then opens a single point through PCS. This is a different closing from the factored/identity direct PCS route. Removing that preliminary reduction does not remove WHIR's own lane folds and terminal sumcheck.

## Minimal new keyed mode and APIs

Proposed, not implemented:

- WordProgram::with_repeated_blocks_direct_opening(self) → Result<Self>. It first selects existing tight repeated transport, then adds an independent direct-opening flag/domain/context label before W is committed. Reject combinations with dyadic factored/staged/fused selectors in both call orders and in validate_transport. The direct flag is invalid without repeated transport. Existing selectors, domains and formats remain unchanged; no automatic planner/default switch.
- WordProverSession::finish_dense_linear_profiled(self, coefficients: &[E], target: E) → Result<(Vec<u8>, WordOpeningProfile)>. Require coefficients.len() == word_count, derive the unchanged config with log_inv_rate = 1, convert the exact prefix to native F128, and call the existing dense PCS API. No factored_geometry or dyadic layout call. Record conversion/preparation, PCS and cleanup rather than attributing all cost to PCS.
- WordVerifierSession::finish_direct_functional(self, evaluate: impl Fn(&[E]) → Option<E>, target: E) → bool. Mirror existing direct reader: batch-grind check, sample lambda, call verify_whir on target + lambda·ood_value with basis q_MLE(z) + lambda·ood_weight(z), then require transcript exhaustion. Reject callback failure or wrong point dimension rather than silently accepting a zero fallback. The existing closure API takes Fn, so use an explicit failure flag checked after verification if adapting Option to its scalar callback.
- In repeated proving/verification, keep the exact current ImageTerms → checked repeated pullback q,c. Pass eta = aggregate_local_target + c. The verifier independently constructs q and supplies evaluate_dense(&q, z), not coefficients read from the proof. Keep the empty logical primary's existing committed dummy word with q = [0].

The existing [evaluate_dense](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/word_chiplets/weight_table.rs#L138-L167) is the exact zero-extended MLE in ordinary LSB-first address order. It accepts a full PCS point even when q is a shorter prefix, retaining all high zero selectors. WHIR rotates its internal lane/tail challenges back to address order before [its one initial-basis evaluation](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/verifier/src/whir.rs#L297-L310). Do not rotate again or shrink the evaluator to the live-prefix point width.

This retains compact repeated description, tight frame-major W, unchanged direct image writes, grouped row-stream adjoint and local chiplet proofs. There are no dyadic primary/secondary tiles in the new hot path, and no new transport sumcheck or hint. Historical constructor admission cost remains separately reported.

## Complete target and Fiat–Shamir schedule

1. Bind the static program, original counts/tuple templates/public boundaries and new mode in the context before committing W. Keep [the existing commitment and initial OOD](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/word_chiplets/word_opening.rs#L100-L153).
2. Preserve full-E permutation challenges and the explicit paired-K projections, all local chiplet protocol/grind/normalization stages, both permutation terminal lanes, and all 75 Keccak input/midpoint/output ports. The already checked adjoint applies K coefficients outside Phi and keeps original affine corrections.
3. Fix every local target/terminal value before the existing fresh family weights. Deterministically derive q and eta from those synchronized public/transcript values; q is not a witness-chosen opening weight.
4. The PCS API retains BATCH_GRINDING_BITS = 13, then samples fresh lambda and proves inner(q + lambda·eq(ood), W) = eta + lambda·ood_value. Both q and eta are fixed before lambda. Do not recompute eta from W. No coefficient hash is needed because q is deterministically verifier-derived; do not hash challenge-instantiated coefficients into a pre-gamma context.
5. Retain the exact WHIR config, base rate 1/2, query table and OOD/fold/query grinds ([pinned constants/config](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/verifier/src/whir.rs#L10-L92)). This is the existing direct-opening protocol over the 128-bit challenge field, using the pinned security target, not a new claim of 128-bit security. Do not sample the baseline mixed opening's 16 unused map scalars: those belong to the old format, while the direct API samples only its fresh lambda after its batch grind.

The verifier's linear-time coefficient construction and evaluation are deliberate and permitted for this prototype. No succinctness or arbitrary-matrix preprocessing claim is made.

## Actual basis, materialization and proof costs

Let P = committed word_count including any dummy, D = 2^stack_log, R = 2^config.folds[0] = 64, M = D/R and V = ceil(P/M) written lanes. The [identity basis](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/pcs/src/stack_open/basis.rs#L645-L684) has M coordinate-selector columns plus one OOD column. It allocates A with R(M + 1) F128 entries and copies the coefficient prefix into their lane rows; unused positions stay zero. Its coordinate projection [copies K words into F128 columns](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/pcs/src/stack_open/basis.rs#L400-L427), while retaining a separate factored OOD projection.

Consequently, the new route removes the two preliminary D-sized tables and that reduction, but is still an O(D) identity-basis/projection prover. It must not be described as the old sparse factored PCS cost. The existing [first projection](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/pcs/src/whir_lanes.rs#L221-L259) allocates two slots per written lane through [project_rows](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/pcs/src/stack_open/basis.rs#L239-L286), plus partial-task buffers and subsequent copies. Bounds/profile must expose these, not promise lower peak RSS.

For the million-ADD parity control P = 3,145,729, D = 4,194,304, M = 65,536, V = 49:

| Allocation geometry | Payload bytes |
| --- | ---: |
| Existing E coefficient prefix q | 50,331,664 |
| Straight native coefficient conversion | 50,331,664 |
| Identity A: 64 × 65,537 F128 | 67,109,888 |
| First projection rows: 49 × 2 × 65,537 F128 | 102,762,016 |
| Baseline preliminary pair of D-sized E tables | 134,217,728 |

These are individual source-derived allocation sizes, not a summed peak or measured timings. The native prefix is dropped after filling A; other lifetimes/temporary projections require actual profiling. A first minimal wrapper may retain the explicit conversion copy; do not add unsafe E/F128 casts or a dependency rewrite.

The M+1 columns/A/q are internal and are NOT transmitted as a witness-size hint. For fixed stack/config/written lanes, WHIR sends the same bounded fold-table sizes, recursion commitments, query/Merkle openings and residual polynomial regardless of basis-column count ([reader schedule](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/verifier/src/whir.rs#L251-L310)). The removed preliminary d = ceil_log2(P) quadratic rounds serialize two E scalars each plus one terminal word scalar; at d = 22 this is 720 scalar bytes before any round nonces. New domains/challenges can change nonces and Merkle deduplication, so this is not a prediction of the net proof-byte delta. Proof compactness is retained while verifier work remains O(P).

## Review gate, then a fair load-balancing comparison

After approval, implement only the selector, coefficient-only session boundary and protocol dispatch. No local arithmetic, Phi, repeated-map/adjoint or PCS-kernel changes. Required controls: empty/dummy, field-only, Boolean/mixed, odd/short/ragged prefixes, nonunit/affine maps, full-E packets with both lanes, and LE/BE Keccak including MID. Validate q/constant against independent dense arithmetic and proper zero-extended off-cube evaluation; all existing term admission must precede zero-row elision.

Produce actual wrong local-result, target, constant, count/map/boundary and midpoint proofs; reject trailing data and every cross-key/mode combination. Retain old formats' exact complete proof streams. New keyed-mode bytes naturally differ; do not require equality to the old preliminary-SC format or relax controls to force equality.

Only after these complete gates, root should measure the new and old repeated routes on cold/fragmented components and scaled total work, retaining old Rs64 and homogeneous ADD as controls. Include full prover/verification, conversion, basis/projection, PCS, cleanup and actual peak RSS. Never estimate a speedup by subtracting previous table/SC medians: this candidate changes the work performed inside PCS.
