# Fixed XOR reduction in the adjacent dot kernel

Status: isolated kernel candidate, awaiting actual proof parity and timing. The base is main `322d09d53314dad26fb4fab6538ed285270e78a4`. Program construction, statements, field basis, protocol parameters and dependencies are retained. No topology-plan code is included.

## Kernel and equivalence

For equal-length field arrays L and R, let j range over complete adjacent pairs. The kernel returns [P₀, 0, P₂], where

P₀ = Σⱼ L₂ⱼ R₂ⱼ,

P₂ = Σⱼ (L₂ⱼ + L₂ⱼ₊₁)(R₂ⱼ + R₂ⱼ₊₁).

Each 16-element chunk contains eight pairs. The candidate uses the donor's even/odd deinterleave and public `mul_unreduced4` twice for each eight-product dot. It explicitly XORs those eight unreduced products. Reduction to F128 is linear over XOR, so accumulating unreduced chunks and reducing once per complete sum gives the same P₀ and P₂. The leftover complete pairs follow the donor's scalar path; an unpaired final element contributes nothing. Equal-length checking is retained.

The specialized implementation is selected at compile time on x86-64 with AVX2 and VPCLMULQDQ, without AVX-512F. All other configurations call the original donor. The implementation uses public safe primitives and leaves the shared pinned dependency checkout unchanged.

Source: [dispatch, fixed reduction, tails and deferred reduction](https://github.com/morgana-gpt/zoltraak/blob/378b6440f143cdc2bfe003a8228975b193d3159f/src/kernels/sumcheck.rs#L6-L64). Pinned reference: [donor adjacent dot loop](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/pcs/src/whir.rs#L323-L353), [original eight-product iterator reduction](https://github.com/morgana-proofs/leanVM/blob/14dd27313b57f291d5480d2b0fdfbb2c55f55314/crates/experimental_prover/primitives/src/field/f128x8.rs#L249-L256).

## Validation

The exact maintained kernel/test module was compiled into a focused native oracle executable using the tool-profile pinned dependencies. Both scoped checks pass:

- Fifteen lengths cover empty, short, vector boundaries, scalar tails and odd zero padding; results agree with the donor and direct field calculations.
- All 128 × 128 even-lane basis products, dense opposite lanes and a nonzero high-limb odd tail agree with donor and scalar field outputs across 2,048 vector chunks.

The generic default-feature library and native all-target compilation checks pass. [Oracle source](https://github.com/morgana-gpt/zoltraak/blob/378b6440f143cdc2bfe003a8228975b193d3159f/src/kernels/sumcheck.rs#L71-L145), exact commands and output are recorded in `IRs/data/adjacent-dot-fixed-xor-validation.json`.

## Static native assembly

| `product_round` property | Main baseline | Kernel candidate |
| --- | ---: | ---: |
| Function bytes | 4,058 | 3,548 |
| Instructions | 759 | 675 |
| Stack reservation, bytes | 528 | 152 |
| Instructions referencing `%rsp` | 52 | 24 |
| Carry-less multiply instructions | 66 | 66 |
| Out-of-line `Chain::fold` calls | 0 | 0 |

The unadopted topology probe had two hot iterator-reduction calls per chunk; this candidate directly expresses the fixed XOR and emits no such calls. Static counts do not establish a speedup. The unchanged `fold_adjacent` also receives a different register allocation: 2,262 → 2,274 function bytes, 392 → 248 stack-reservation bytes, with the same 33 carry-less multiplies. Whole-proof effects require actual comparison rather than assuming other generated code is identical.

## Frozen runtime provenance

The maintained tool build uses `cargo build --release --locked --manifest-path tools/evm-message-proof/Cargo.toml` with `RUSTFLAGS='-C target-cpu=native'`, default/prover/BitZ features. Tool lock SHA256: `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`. Compilation checks use the separately recorded root lockfile.

The frozen current-key harness is identical in both arms: 985 source components, 998 total components, 445 source visits, 17 Keccak calls and 35 public rows per copy. Shared source SHA256 is `6d64112b211a572e2884e8591161042d63737c078990dd5bf265cae6d5ce9ce3`. The candidate executable SHA256 is `e1dbe7b3de73c50c8d6822ad8bc1b58fae963f0908d688dc874fdd4bc0b14f93`; library SHA256 is `df5aaf0b2c2bea6960ade0afe30cc5d99371394ae4511637f1dd74876ff76b47`. The exact key assertion remains in prove mode. No proof was run by this child.

Raw build/link/fingerprint, oracle and assembly records are in `IRs/data/adjacent-dot-fixed-xor-{build,validation,assembly}.json`. Root will run the matched proof comparison before any main-branch adoption.
