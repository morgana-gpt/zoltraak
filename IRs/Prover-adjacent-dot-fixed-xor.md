# Fixed XOR reduction in the adjacent dot kernel

Status: **hold adoption**. The matched actual proofs are byte-identical, and source-fold medians improve by about 2 ms, but whole-proof results are mixed and the 512-copy candidate is 4.92% slower in this sample. The base is main `322d09d53314dad26fb4fab6538ed285270e78a4`. Program construction, statements, field basis and protocol parameters are retained. No topology-plan code is included.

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

## Matched actual proof results

Root ran one warmup and three measured samples at each of 1, 2, 3, 4, 64 and 512 copies, separately for each frozen executable. Each measured round rotates the first size. Both arms use the same program identity, profile, 24 backend workers and 48 Rayon workers. Packing, cloning the packed input, compilation, key preparation, verification and negative checks are outside the proving timer. The six sizes are repeated closed PermCS workloads with repeated run/state/allocator origins, rather than one larger EVM message, a transaction batch or a block.

| Copies | Baseline median, ms | Candidate median, ms | Candidate change |
| --- | ---: | ---: | ---: |
| 1 | 206.559 | 197.240 | −4.51% |
| 2 | 215.346 | 222.601 | +3.37% |
| 3 | 214.152 | 219.796 | +2.64% |
| 4 | 218.134 | 213.832 | −1.97% |
| 64 | 380.553 | 381.364 | +0.21% |
| 512 | 1,296.220 | 1,359.959 | +4.92% |

The source-fold stage's medians across these sizes are 10.449–10.718 ms before and 8.577–8.918 ms after, saving 1.531–2.130 ms. Seventeen of the eighteen measured paired samples improve that stage. The exception is the candidate's 512-copy second sample at 12.358 ms. These are descriptive ranges over three samples, not confidence intervals or a claim that every sample improves.

At 512 copies, the inclusive common quadratic layer median increases from 925.713 to 979.566 ms, while the whole-proof median increases by 63.738 ms. The changed kernel is not directly used by the scalar cubic row loop. This observation does not identify the cause of the common-stage difference; nested spans and differences of medians should not be added as an exact timing decomposition. The roughly 2 ms local saving does not justify adoption against the mixed end-to-end measurements.

The first warmup costs 899.026/883.379 ms in baseline/candidate and is excluded from the table. Compile time is 5.247/5.247 s and key preparation is 20.082/20.076 s, separately. This report does not combine those setup costs with reused-key proof latency. RSS in the raw reports is the cumulative process high-water mark.

All 38 retained proofs report acceptance and rejection of the changed public statement. Each of the 19 matched baseline/candidate proofs is byte-for-byte identical, including warmup. The three measured proofs are identical within each size, and warmup matches the measured 1-copy proof. The six header files and six statement files match byte-for-byte between arms; validation records and static key/profile/layout fields match too. As in the retained harness, the negative check flips the first public packet tag from 89 to 88. It is not an independently mutated semantic output/root claim.

The independent audit checked saved results, hashes, counts, statement repetition, header alignment/count blocks and PCS lane footers. It did not rerun a verifier, proof, key setup, build or oracle. Statements retain one entry anchor, with other counts/public rows multiplied by copies. Actual frame words are 15,228n + 1; packed words add 25 checkpoint words for each of 17n native Keccak calls, giving 15,653n + 1. Port words are 34,038n + 2, preserving the anchor's two-word receipt once. These counts and all layouts match in both arms.

Raw reports are [baseline](data/adjacent-dot-fixed-xor-runtime-baseline.json) and [candidate](data/adjacent-dot-fixed-xor-runtime-candidate.json). The [summary](data/adjacent-dot-fixed-xor-runtime-summary.csv), [full selected-stage ranges and samples](data/adjacent-dot-fixed-xor-runtime-ranges.csv), [individual runs](data/adjacent-dot-fixed-xor-runtime-runs.csv), [audit](data/adjacent-dot-fixed-xor-runtime-audit.json), [proof hashes](data/adjacent-dot-fixed-xor-runtime-proof-files.csv) and [artifact hashes](data/adjacent-dot-fixed-xor-runtime-files.csv) retain the measured evidence. Proof binaries and large statements stay on HDD under `workload-scaling-fixed-xor-{baseline,candidate}`.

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

The follow-up read-only disassembly audit found identical normalized instruction streams in nine selected cubic functions, including `local_round_part`, `BooleanRows.value`, Boolean/scalar message wrappers and workers, `Cubic.bind` and its two chunk bodies. Function sizes, opcodes, registers and stack references match in these bodies. In particular, `local_round_part` remains 1,501 bytes and the Boolean message worker remains 1,892 bytes. Thus this inspection supplies no evidence for a changed register allocation in those particular loops.

Normalization removes instruction addresses/comments and RIP-relative displacements, preserves registers/stack offsets/immediates/opcodes, and expresses internal branch targets relative to each function. It does not identify all indirect callees/data targets or rule out different caller code, placement, alignment or cache effects. No timing cause follows from this static match. Exact symbols, counts, normalization rules and hashes are in [the hot-function audit](data/adjacent-dot-fixed-xor-hot-functions.json).

## Frozen runtime provenance

The maintained tool build uses `cargo build --release --locked --manifest-path tools/evm-message-proof/Cargo.toml` with `RUSTFLAGS='-C target-cpu=native'`, default/prover/BitZ features. Tool lock SHA256: `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`. Compilation checks use the separately recorded root lockfile.

The frozen current-key harness is identical in both arms: 985 source components, 998 total components, 445 source visits, 17 Keccak calls and 35 public rows per copy. Shared **harness source** SHA256 is `6d64112b211a572e2884e8591161042d63737c078990dd5bf265cae6d5ce9ce3`; this is not the component-library JSON hash. The candidate executable SHA256 is `e1dbe7b3de73c50c8d6822ad8bc1b58fae963f0908d688dc874fdd4bc0b14f93`; library SHA256 is `df5aaf0b2c2bea6960ade0afe30cc5d99371394ae4511637f1dd74876ff76b47`. The baseline executable SHA256 is `8a4aecbed89f6c69c117494fb56d9e05de218fa92718c08e59f82b0e38cb3c94`. The exact key assertion remains in prove mode. The raw report's `baseline_commit=1ac228e…` is a historical harness marker; runtime provenance is the frozen build manifest.

The matched program ID is `404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f`, with Ordinary Boolean backend, chunk bits 8, x/y maximum 24, z maximum 16, protocol 14 and log inverse rate 1. The maximum source resource tuple has 52 words; physical tuple words are 56; global input/output bits are 14/13. Both arms have the same per-size header, commitment domains, native calls and proof lengths.

The compiler/features/profile/native flags match between the recorded library fingerprints. Donor, primitive-field, PCS, parallel and verifier dependency fingerprints match. Three local packages (`zoltraak_dsl_macros`, `zoltraak_witness_runtime`, `zoltraak_bitz`) and the source-path fingerprint differ. Source/manifests/locks/local dependency trees are unchanged between the baseline source-equivalent commit and base main; the candidate changes only the recorded kernel. Fingerprint differences are not evidence of a dependency revision or a demonstrated timing cause. They remain an explicit limit on attributing whole-crate effects.

Raw build/link/fingerprint, oracle and original kernel assembly records remain in `IRs/data/adjacent-dot-fixed-xor-{build,validation,assembly}.json`. All 13 manifest file entries still match their frozen hashes. Root completed the matched proof comparison; adoption remains held pending an isolated explanation or a candidate with consistent whole-proof benefit. No new proof or oracle was run for this report.
