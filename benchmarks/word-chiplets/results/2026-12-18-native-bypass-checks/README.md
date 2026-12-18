# Native ordinary claims bypass the extra staged frontier

The opt-in `with_staged_native_bypass` mode routes a whole local claim directly into T2 when every term is ordinary. If any term is additive, the whole original local target and term list remain in the packed frontier. No local target is subdivided. FieldMul and both paired K lanes of permutation claims can therefore avoid the redundant frontier; Boolean families keep their existing reduction.

All frontier raw terminal port values are fixed before fresh per-port transport weights and the native aggregate's independent weight are sampled. Direct terms keep their original points, including high zero-address factors. T2/M/T1 and affine constant subtraction retain their existing algebra. The new schedule is bound into the program key before W; verification never falls back between formats.

The bounded complete-proof checks pass:

- 23 new-mode full proofs: native FieldMul, ring-only, mixed, entry receipts and paired-E buses with empty/unequal sides and public boundaries.
- 92 malformed/trailing rejections, five generated complete false-proof rejections and 28 cross-mode-key rejections.
- Eight additional transport-only complete proofs with long original Φ/native points, repeated ports, and a mixed ordinary/additive list kept whole in the frontier.
- 32 transport false-claim/trailing rejections, including three empty nonzero-target inputs rejected before proof generation; 31 malformed native inputs rejected without panic.
- All 20 short plus four retained large old staged streams and two legacy dense/factored streams remain byte-identical. Their 84 malformed/false controls pass.

Native-only profiles confirm zero frontier ports and zero frontier prefix allocation. Counts include N = 0, 1, 3, 63, 64, 65, 129, and the transport harness additionally covers 127. Native guards reject unsupported shapes, empty references, invalid ports, points shorter than the live cube, points longer than 24 coordinates and uncovered tile dimensions before slicing. A scalar point is valid for a singleton; it is not rejected merely for having zero coordinates.

Implementation: [whole-claim routing](https://github.com/morgana-gpt/zoltraak/blob/2ecf1a33607ddd32c3a458eabe40a9e8b7556832/src/word_chiplets/protocol.rs#L198-L226), [keyed mode](https://github.com/morgana-gpt/zoltraak/blob/2ecf1a33607ddd32c3a458eabe40a9e8b7556832/src/word_chiplets/protocol.rs#L348-L362), [direct-point validation](https://github.com/morgana-gpt/zoltraak/blob/2ecf1a33607ddd32c3a458eabe40a9e8b7556832/src/word_chiplets/staged.rs#L272-L304). Exact old/new wire behavior is exercised by the retained commands in `native_bypass_check_run.py`. `manifest.json` binds the actual compiled library hashes and commands; `families.json` retains full profiles.

No performance claim is made here. The new keyed mode intentionally has different proof bytes, while the retained old mode preserves its streams. Security and grinding are unchanged. This is transport optimization, not shared operation/ring rounds or a new succinctness claim for arbitrary public plans. The standalone transport harness claims no opcode semantics.

The initial build caught a Rust parameter name shadowing the existing conversion helper. It was fixed before the successful 52.69-second release build; the preflight log remains local in the artifact. No final control failed. Frozen artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/native-bypass-v1`.
