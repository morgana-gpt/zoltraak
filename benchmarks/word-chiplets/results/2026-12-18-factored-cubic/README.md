# Factored public weights in the existing word cubic sumcheck

At 1,048,576 matched u64 additions, old Rs64 without chiplet T2 has a 211.64 ms median and the arithmetic-only direct word candidate has a 243.96 ms median: a 32.32 ms / 15.3% remaining gap. The candidate preserves all 33 retained complete proof streams checked here. The independent checker matches 1,164 full round polynomials across 192 cases, including nonzero incoming claims, ragged zero siblings and zero public factors. No arithmetic or proof control failed.

The compiled source is `20711ceeb761e380ea07705faf48cbaf6868541f`, isolated from the packed-primary M/T2 optimization. All runs use the System allocator, four native workers and four Rayon workers, with a 24 GiB address-space limit. Security, grinds, packing axes, keys, full polynomial encoding and challenge order are unchanged.

## Change

The word And/Add/Mask arithmetic reducer keeps the public weight as a tensor of two-leaf factors. It owns one flat array of `[a,b,c]` triples and binds only those three columns. It preserves the seven fixed RS64 low-axis factors and every high equality factor, including fixed zero-address selectors. The initial running claim is the generally nonzero RS64 message evaluation. [Production entry and factors](https://github.com/morgana-gpt/zoltraak/blob/20711ceeb761e380ea07705faf48cbaf6868541f/src/word_chiplets/and64.rs#L201-L228), [flat fold](https://github.com/morgana-gpt/zoltraak/blob/20711ceeb761e380ea07705faf48cbaf6868541f/src/verifier/prover/rs64.rs#L342-L371).

For current weight w(t) = w₀ + (w₀ + w₁)t and residual h(t) = h₀ + h₁t + h₂t², the incoming claim gives C = (w₀ + w₁)h₀ + w₁(h₁ + h₂). When w₁ ≠ 0 the reducer recovers h₁ from C; when w₁ = 0 it computes h₁ directly. It always emits all four coefficients of w(t)h(t) through the existing serializer. This is an internal prover computation, with the same verifier equation. [Exact response and zero-leaf fallback](https://github.com/morgana-gpt/zoltraak/blob/20711ceeb761e380ea07705faf48cbaf6868541f/src/word_chiplets/factored_cubic.rs#L144-L165).

The first seven bindings stay inside their original 128-record blocks. Only the collapsed block heads are compacted; subsequent bindings operate on that short prefix. Missing siblings are literal zero. The existing generic dense reducer remains available to the unrelated Boolean GKR layers, and the old RCS fold is unchanged.

At 2²⁰ records, the removed payload is the 64 MiB `[weight,a,b,c]` table and the accompanying 48 MiB nested folded-triple copy. The candidate instead owns one 48 MiB triple buffer plus approximately 128 KiB of public row weights and short factor/look-up arrays. These are derived buffer sizes, not measured whole-process peak RSS or a speedup.

## Exact checks

| Check | Result |
|---|---:|
| Independent arbitrary-field cases | 192 |
| Exact full round polynomials | 1,164 |
| Forced zero-leaf rounds / zero-prefix cases | 73 / 30 |
| Dimension rejections | 2 |
| Retained staged streams, short / large | 20 / 4 unchanged |
| Retained dense and direct legacy anchors | 2 unchanged |
| Targeted complete arithmetic cases | 28 accepted |
| Targeted arithmetic negative controls | 105 rejected |
| Additional retained Mask streams | 6 unchanged |
| Current direct 1M Add salt-1 stream | unchanged |
| Staged malformed or trailing controls | 80 rejected |
| Staged actual generated false proofs | 4 rejected |

The staged suite runs against both frozen reference and candidate runtimes. The arithmetic suite includes Add carry boundaries, affine 256-bit carry links, AND, narrow multiplication and both Mask modes. Mask uses six internal records per source invocation, exercising a different live-prefix geometry. The six extra saved Mask streams cover 1, 65 and 129 invocations for both modes. No local-only proof substitutes for the complete commitment, permutation, transport and WHIR checks.

Reproduction is recorded in [retained-manifest.json](retained-manifest.json), [arithmetic-manifest.json](arithmetic-manifest.json) and [math-manifest.json](math-manifest.json); [summary.json](summary.json) indexes the outcomes. Runtime library hashes are frozen in [runtime-manifest.json](runtime-manifest.json). Local binaries and proof bytes are retained under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/factored-cubic-v1` and are not committed.

Two compile-only harness issues were corrected before execution: the direct-source checker needed the public equivalent of a crate-private error constructor, and the arithmetic runner needed the explicit `leanvm_verifier` alias. Neither was a polynomial or proof failure. Their preflight logs remain in the local artifact directory.

## Matched complete old Rs64 versus direct word comparison

Both backends use the exact frozen arithmetic runtime above, identical nonoverflowing u64 addition inputs, three primary words per invocation, the same public nonce/entry receipt, the same security/rate/grinding settings, and complete commitment, permutation and final-opening stages. The word Add ports remain `[a,b,sum,0,a XOR b XOR sum]`; only bit zero of the final residual is constrained. Primary packing is inside both outer timers. The packed-primary M/T2 optimization is absent.

There is one warmup and three fresh deterministic salts per backend, with alternating backend order. All eight sampled proofs verify; two additional traced proofs match their sampled streams, both retained salt-1 anchors match, and both generated wrong-sum proofs reject. No standalone local IOP replaces the full proof.

| Backend | Median outer time | Range | Median verification |
|---|---:|---:|---:|
| Old Rs64, without chiplet T2 | 211.64 ms | 202.63–227.60 ms | 4.70 ms |
| Direct word, factored cubic | 243.96 ms | 235.15–294.17 ms | 4.49 ms |

The previous exact-parent comparison reported 207.34 / 268.65 ms in a separate run. Those medians are context, not a serialized parent/candidate speedup measurement. The current pair still shows a material whole-proof gap. Combined-process peak RSS was 440,272 KiB (429.95 MiB); this is not an isolated per-backend peak.

The separate byte-identical diagnostic pair took 223.25 / 246.78 ms. Its 23.53 ms difference is not the sampled median difference. Selected scopes are:

| Diagnostic scope | Old Rs64 | Direct word |
|---|---:|---:|
| Primary packing | 12.71 ms | 14.07 ms |
| Scatter and maps / fused M+T2 generation | 3.01 ms | 20.67 ms |
| Commitment plus OOD | 46.59 ms | 68.45 ms |
| Whole common local / Add family | 43.79 ms | 56.27 ms |
| Universal contraction + initial tiling / word public batching | 25.11 ms | 0.07 ms |
| Final opening | 90.60 ms | 86.69 ms PCS + 0.48 ms wrapper/cleanup |

The generation scope is not a T2-only cost. The named phase differences must not be summed from independent medians. Full traces, including nesting and unassigned exclusive work, are retained in [comparison.json](comparison.json).

Inside the direct local stage, RS64 message generation is 15.90 ms, the new flat field fold is 13.95 ms, factored cubic responses plus binds are 10.08 ms, and five raw-slice normalizations total 7.23 ms. The cubic payload/copy reduction is accompanied by a slower flat field fold: the earlier parent diagnostic had a 3.47 ms nested word fold, while this run has 13.95 ms. This is an implementation cost to investigate; it is not evidence that the packing direction itself is intrinsically slower. The current old-Rs64 fold is 3.77 ms but has different row/instance geometry.

Reproduce this bounded pair with `add_attribution_run.py runtime-manifest.json FRESH_OUTPUT`. [comparison-manifest.json](comparison-manifest.json) freezes the exact libraries, input anchors, commands and proof hashes. No security or proof-format change is involved.
