# Experimental single-tiling word compiler integration

Status: source-only integration on the published historical baseline
`81e072a7e9abe54914db83d5b2630ebab5dba04e`. No compilation, proof validation,
performance result or default-backend change is established by this source leaf.

The compiler/stock-wrapper evidence and raw endpoint are sibling branches. Their
common ancestor is `e39f5e325d4680e8275708228ce7bc9cb698f7c3`; neither checkpoint
contains the other. The [12e compiler gate](https://github.com/morgana-gpt/zoltraak/blob/12e5f941dfa668c62ceb613da08708c510e791fd/docs/word-single-local.md#L1-L107)
checks the intermediate stock mixed engine and actual existing word-DSL loop.
The [9d checkpoint](https://github.com/morgana-gpt/zoltraak/blob/9d7116c4ee9c5d38072113654b36eb10510afa70/docs/word-single-tiling-raw-status.md#L1-L18)
explicitly leaves its raw-word/Boolean-only ring endpoint unbuilt. The later
accepted compiler branch `fbf310d4225e70931b98947c7fe9b7e62778ba23` includes the
Narrow21 gate (`e32ca14` / `140c75e`). Its `single_local.rs` and word-module exports
are byte-identical to 9d; its stock bridge differs only by 9d's two-line raw API
re-export. Thus the compiler's accepted provenance remains separate from the
uncompiled raw endpoint. The current integration still requires its own gate.

Only eleven selected Rust files are imported, byte-for-byte from 9d. Four are
new: `single_local.rs`, `single_tiling.rs`, and the verifier/prover `raw_single.rs`
modules. The seven existing files exactly matched the common ancestor before
import: the word-module exports; verifier/prover module exports;
`execution.rs` contraction visibility; `quadratic.rs` separately retained terminal
values; `prover/open.rs` shared projected-column contraction; and the Boolean T1
helper visibility in `prover/tiles.rs`. No other historical branch files, Cargo
descriptions, lockfile, Lean files, witness-runtime dependencies, repeated-map
backend or current EVM/message modules are imported or overwritten.

The stock API is `StockMixedProgram::new(sources, counts, boundary, log_inv_rate)`
with source-frame projection/restoration and ordinary stock proof verification.
It uses one tiling and the old whole-mixed-opening ring switch. Its Boolean
prefix packing is transposed across instances; it must not be described as a
raw-word PCS commitment.

The separate experimental API is `RawWordProgram::new` with the same arguments,
`prove(source_frames) -> RawWordProof`, and `verify(proof)`. It commits the
canonical backend raw words once. It reuses the old instance-first local kernels
on uncommitted transposed preprocessing, then contracts native field/packet and
Boolean obligations separately. Native T1 stays an ordinary word point. Only
the Boolean obligation uses bit T1 and the existing mixed PCS ring switch; the
pure-native path uses the existing ordinary factored PCS entry and OOD claim.
Native, Boolean, full-E packet and OOD obligations remain on the same root.
This mode has its own fixed layout/key/transcript domain and never falls back
to the stock or word-chiplet transport formats.

Supported compiler signatures are FieldMul64, And64, AddCarry64, both Mask64
styles, CodeByte64 and the accepted NarrowMul21 adapter. CodeByte adds four
backend words. Narrow21 adds fourteen words for 896 nonlinear intermediate bits.
Source words remain present exactly once and all backend-only words are explicit.
The raw native packet map is admitted only after checking every K basis vector;
an arbitrary GF(2)-linear map is not silently treated as K-linear. Actual inline
Keccak/KeccakBE and distinguished Mul256 dispatch remain unsupported; the raw
endpoint rejects accelerators. There is no full-catalogue or actual-block bridge
claim here.

The existing frozen91 external dependencies already provide the mixed and
ordinary factored PCS APIs. The integrated RCS library must be rebuilt separately:
its source set has 221 files, versus the prior 217, and its eleven selected source
hashes differ from the prior runtime map. The existing exact7ca runtime checker
must not be bypassed or relabeled as this new binary. Root owns the bounded
four-worker/24GiB build and its separately pinned runtime manifest.

Before adoption, the functional gate must compile both prover and verifier-only
configurations and retain the old key177/accepted proof plus existing stock/T2
anchors. The old contraction wrapper and combined terminal value must preserve
their original transcript. Independently check native/Boolean/mixed relations,
nonunit K-affine maps, full-E packet challenges, projection/restoration,
CodeByte and Narrow21 auxiliaries, zero and odd counts, and public-boundary/call
arity. The raw gate must exercise native-only mode with no Boolean slices/Phi,
Boolean-only and mixed modes, independent native/Boolean result corruption,
wrong counts/layout/entry/boundaries, trailing bytes and cross-mode rejection.
Then replay the existing genuine word-DSL execution loop under the new mode.
Accelerator support and broader EVM witness generation remain separate work.
No timing or new-tiling comparison is authorized by this source checkpoint.
