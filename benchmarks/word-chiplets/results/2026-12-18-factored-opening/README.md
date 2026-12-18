# Direct factored word opening: first complete comparison

The direct factored opening removes the extra dense weight vectors and full-primary closing sumcheck. On this addition fixture it improves the large case by about 21% compared with the baseline word backend, while the small case gets slower. The old backend remains faster at the large size. This is an optional, separately keyed experimental mode; the default proof stream is preserved.

| Additions | Old complete prover | Baseline word complete prover | Factored word complete prover |
|---|---:|---:|---:|
| 4,096 | 25.55 ms [23.02–34.41] | 14.85 ms [14.77–16.53] | 21.38 ms [17.85–21.53] |
| 65,536 | 36.95 ms [31.88–50.17] | 52.13 ms [43.82–53.55] | 41.22 ms [39.99–52.53] |

Each entry is the median and range of three complete proofs after one warmup. The salt changes every round; all three backends get identical logical inputs for each salt. Backend order reverses on alternate rounds. Timers include primary packing, commitment, local arithmetic, the same entry-receipt permutation, and the final WHIR opening. Key/witness generation and verification are outside these prover timers. All use System allocation, four native workers, four Rayon workers, rate 1, 128-bit challenges and the same pinned security/grinding parameters. The scope is the nonoverflowing u64 relation a + b = sum and one public receipt, not a complete EVM execution.

All 24 sampled complete proofs verify. The default old and default word proofs at salt 1 are byte-identical to the frozen 829fda7 baseline at both sizes. Actual wrong-sum factored proofs reject at both sizes, and the baseline/factored verifiers reject each other's formats. An independent geometry/complete-opening harness passes 721 checks and 15 rejection controls, including wrong targets proved with real malformed proofs. These checks cover empty/ragged counts, widths 3/5, nonunit matrix coefficients, affine constants, extra high zero selectors and non-Boolean coefficient evaluations.

The raw [samples](samples.json), [summary](summary.json), [CSV](samples.csv) and exact [linkage/commands](manifest.json) are retained. Runtime source is `ca7f61532c73a9b829cf632693a5244de7cb42f1`; the PCS extension is pinned to `fcb474d481facee5baa19e6dba99dd872db66db5` on our LeanVM fork. The actual `word-transport-proof` Cargo target builds with that dependency. This comparison uses the standalone driver selecting `with_factored_opening()`; the CLI's default remains the baseline mode.

## Work removed and remaining cost

The following are per-stage medians at 65,536 additions. Medians of separate stages need not sum to the median total.

| Stage | Baseline word | Factored word |
|---|---:|---:|
| Local Add64 check | 4.70 ms | 4.73 ms |
| Dense weights / sparse pullback preparation | 9.24 ms | 0.046 ms |
| Full-primary closing table preparation | 4.90 ms | 0 ms |
| Full-primary closing sumcheck | 3.30 ms | 0 ms |
| PCS opening | 22.81 ms | 31.20 ms |
| Whole opening, including preparation/cleanup | 32.04 ms | 31.47 ms |

The factored mode has zero preliminary closing sumcheck rounds and zero bytes in the former pair of closing F128 tables, which used 8 MiB at this size. It also avoids the approximately 5 MiB dense secondary E weights and 3 MiB primary E coefficient vector. The committed primary data, live K64 chiplet images, WHIR domain and security parameters remain the same. These are selected payload sizes, not measurements of peak process memory.

The PCS now consumes sparse additive-map terms directly, using its existing lane-projection and WHIR kernels. This fixture's three source-word columns merge to three additive-map terms. It does not run 192 independent Frobenius point-opening projections. PCS cost is higher in these samples and prevents all removed work from becoming an equal reduction in total time. The changed protocol has different transcript/grinding work, and three samples do not establish how much of the PCS difference is structural. No further performance tuning or broad rerun was performed.

## Protocol boundary

For a public image tile, let h be its fixed high-address equality factor. A source word with matrix coefficient c receives the weight Psi(eq(r_low, visit)), with Psi(v) = batch · c · Phi(input_scale · h · v). The image high factor stays inside Phi. Fixed source-address bits are appended to r_low, preserving the exact zero support on every shorter tile. Affine constants are contracted separately and added to the primary target in characteristic two.

The [word pullback compiler](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/factored.rs#L146-L209) supplies Psi's 128 coordinate-basis images to the existing factored ring kernels. The verifier evaluates the coefficient MLE using its [64 Frobenius terms](https://github.com/morgana-gpt/zoltraak/blob/ca7f61532c73a9b829cf632693a5244de7cb42f1/src/word_chiplets/factored.rs#L71-L90). It does not substitute Psi(eq(r, z)) at a non-Boolean query z. Every functional and the aggregate target are determined from the authenticated program and prior shared transcript before a fresh challenge batches the already-bound OOD claim. The [PCS entry](https://github.com/morgana-gpt/leanVM/blob/fcb474d481facee5baa19e6dba99dd872db66db5/crates/experimental_prover/pcs/src/stack_open.rs#L135-L202) then checks the resulting transparent coefficient function directly against the committed K64 stack with the same WHIR verifier.

The extension leaves the old PCS entry points unchanged. Its PCS dependencies explicitly retain the original pinned primitives, verifier, transcript and worker-pool identities. The new opening mode is bound in the WordProgram context before the primary commitment; there is no verifier fallback between formats. The generic common-round scheduler has not been implemented by this change, and no broader EVM/resource semantics claim is added.
