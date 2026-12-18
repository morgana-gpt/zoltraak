# Native-word and Boolean-only ring endpoint

This is a source plan, not an implemented backend or performance result. The passing StockMixedProgram proves local constraints and packets through the unchanged old mixed engine, whose final opening still ring-switches everything. The requested endpoint reuses its local arithmetic engines while separating native-word and Boolean-bit authentication.

## 1. Retain independently bound local targets

The old common layer already checks native field rows, Boolean Rs64 rows and the permutation frontier. It serializes the native ABC values, the Boolean normalized value and the permutation child values before sampling their fresh terminal mixing weights. Preserve those existing messages/challenges, but return typed obligations instead of only their sum:

* `NativeTargets`: the native ABC aggregate and gamma-weighted packet aggregate, with their field/row/instance/component points and original fresh weights.
* `BooleanTarget`: the Rs64-normalized ordinary Boolean ABC aggregate at its complete instance point.
* Existing accelerator bit endpoints, when their exact old ABI has been implemented.

Each target must be reconstructed from already checked transcript values. Never ask a prover to partition a previously combined target freely. The old verifier currently combines these values at [its final local reduction](https://github.com/morgana-gpt/zoltraak/blob/45a234998540275575f94a081ff0a498d0cce300/src/verifier/quadratic.rs#L315-L366). Its Boolean Rs64 packs six **instance** coordinates; all low-instance normalization must finish before forming these obligations. No native high-point factor is commuted through a Boolean ring map.

## 2. Bind two public source-coordinate views

Keep one physical compact commitment W. Derive both public views from the canonical compiler before W is committed:

* Native view: every physical source word is one K coordinate. Native FieldMul rows are the compiler's retained `native_word_rows`. Packet fields also retain physical-word affine maps; multiplying them by full-E gamma produces E coefficients on K witness words. They must not first be contracted as bit-source columns.
* Boolean view: only actual bit-prefix words are exposed as Boolean columns. Their exact GF(2)-linear affine images supply Boolean R1CS rows.

The prepared key binds these maps, packet domains/arities, public counts/boundaries, physical frame projection and the split protocol mode. Preprocessing checks the native-word maps expand to the same source/packet functions as the legacy mixed maps. No prover-supplied coefficient table or witness-size verifier hint is introduced. General field residuals stay in native sumchecks; fixed 128 Boolean pack weights remain restricted to Boolean residuals.

## 3. Separate matrix contraction, then one primary layout per view

Run two source contractions, retaining the same sparse visit-first approach:

* Native target → one ordinary evaluation of the physical-word source table → word T1 → `NativePoint {point,value}` on W.
* Boolean target, with any supported accelerator bit endpoints → one bit-source evaluation → bit T1 → `BooleanSlices {word_point,values[64]}` on W.

This is one physical primary layout with two public views, and no secondary tiling. Native contraction has a physical-word column axis, not the old expanded Boolean column axis. Ordinary field multiplication therefore stays native. Prover buffers contain actual per-component visit/column prefixes and projected columns; do not construct component × maximum-visits × maximum-width rectangles.

Affine constants are weighted by the actual live-instance prefix. Zero-count components have zero affine source value. Component equality weights precombined into a coefficient table must be evaluated as that table's MLE; replacing it by a product of off-cube MLEs is incorrect. Retain the old visit-first contraction strategy rather than composing a separate additive PCS map per source edge.

Native T1 needs an admitted whole-word copy layout even for words also used by Boolean rows. Verify bit-prefix tiles have whole-word offsets/widths before converting their source/local offsets to word coordinates, or derive the canonical word layout directly from the same public frame dimensions/counts. An arbitrary partial-bit legacy header cannot simply be reinterpreted as a native-word tile. This alignment check is a concrete implementation gate.

The two matrix/T1 reductions use ordinary degree-two product rounds. They can run sequentially first; no common-round scheduler rewrite is needed. Their transcript/round budget and target mixing are explicit in the new keyed mode. Public verifier work remains traversal/evaluation of prepared matrix and tile descriptors; no logarithmic cost claim for arbitrary layouts follows from the bounded scalar handoffs.

## 4. Ring-switch only the Boolean obligation

Fix the native terminal value and every Boolean slice value before sampling Phi and the fresh global PCS batching weights. For Boolean slices s_i(r), the ring target is Σ_i X^i Phi(s_i(r)); its word-functional coefficient is the MLE of u ↦ Phi(eq(r,u)), evaluated off cube by the proper Frobenius expression. The native claim remains an ordinary word evaluation throughout.

Batch the native point, Boolean ring obligation and preexisting OOD claim in the same existing mixed PCS opening against the original root. The donor already accepts ordinary `StackClaim::Point` values beside `RingSwitchClaim` values in [one mixed WHIR call](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/pcs/src/stack_open.rs#L305-L322). The pure-native case emits no 64-slice message and no Boolean T1; any API's unused map-challenge sampling must be mirrored explicitly, not confused with a ring reduction of native data.

## Implementation boundary and acceptance gate

The minimal core change is a typed terminal result from the existing common local layer plus separate native-word/Boolean-bit contraction/T1 entry points. The old StockMixedProgram and current T2 modes remain intact. Use a separate prepared-key/domain variant so neither verifier can fall back to another closing format.

Before any architecture comparison: accept pure FieldMul, pure Boolean and mixed fixtures with the same original commitment; reject independently corrupted native and Boolean obligations; reject changed frame views, masks, counts and public boundary packets. The pure-native verifier must never read a 64-slice message. Then connect real EVM sources and distinguished accelerator ABIs as their compiler support lands. This plan does not authorize transport tuning or claim the first stock-wrapper gate completes the requested baseline.
