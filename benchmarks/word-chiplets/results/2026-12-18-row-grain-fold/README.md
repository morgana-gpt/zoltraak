# Row-grain flat field fold and separate commitment diagnostics

The row-grain candidate passes 208 exact-output comparisons against both the published nested fold and the first flat fold. All 33 retained complete proof streams remain identical: 20 short staged, four large staged, two legacy, six Mask and the current direct 1M Add anchor. The targeted arithmetic suite accepts 28 complete cases and rejects 105 controls; the staged suite rejects 80 malformed/trailing inputs and four actual generated false proofs. No arithmetic or proof control failed.

This candidate changes only the field-fold allocation and loop grain. It keeps one flat `[a,b,c]` output, but each parallel task handles an entire source row using the original nested fold's byte-lookup loop. The rows partition the output allocation; a short last row initializes only its live prefix. The old fold and previous record-grain fold bodies are extracted verbatim by the checker, with source hashes recorded. No packing, equation, transcript, challenge, security or verifier change is involved.

The first flat implementation selected a source row for every record-level task. The pinned pool batches task indices into guided ranges, so that was not one atomic counter claim per record, but its task body lost the old row-local inner-loop shape. This check does not identify a particular machine-vectorization cause. The measured comparison below shows only a modest whole-proof change.

The compiled runtime source is `8ff3f21e10fa506eee172fc96d98e1deec62885f`. Its separate diagnostic commit splits word commitment preparation into stack collection, written-lane padding, complete PCS commitment, transcript setup and OOD sampling. Actual public lengths and capacities are tracing fields. The timing subscriber records those fields separately from inclusive/exclusive wall times; no diagnostic data enters a key or proof. No PCS dependency changes were made.

Exact source extraction/compile commands and frozen hashes are in [math-manifest.json](math-manifest.json), [retained-manifest.json](retained-manifest.json), [arithmetic-manifest.json](arithmetic-manifest.json) and [runtime-manifest.json](runtime-manifest.json). Artifacts, binaries and proof bytes remain under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/fold-grain-v1`. The first runner invocation found its parent output directory missing; the runner was corrected to create parent directories before any compilation or execution.

## Matched complete ADD pair

For 1,048,576 nonoverflowing u64 additions plus the same public nonce/entry receipt, the same frozen runtime runs old Rs64 without chiplet T2 and the direct word path. Both include primary packing, commitment/OOD, permutation, local relations and the complete final opening. This runtime excludes the separate packed-primary M/T2 optimization. It uses the System allocator, four native workers, four Rayon workers, the existing rate/security/grinding settings, one warmup and three fresh deterministic salts with alternating backend order.

| Backend | Median outer time | Range | Median verification |
|---|---:|---:|---:|
| Old Rs64, without chiplet T2 | 213.10 ms | 202.53–228.43 ms | 4.59 ms |
| Direct word, row-grain flat fold | 242.76 ms | 234.76–280.22 ms | 4.53 ms |

The median gap is 29.67 ms / 13.9%. All eight sampled proofs verify; two separately traced proofs are byte-identical to the measured streams, both saved salt-1 anchors match, and both actual generated wrong-sum proofs reject. Combined-process peak RSS is 438,644 KiB (428.36 MiB), not separate backend peaks.

The prior arithmetic-only record-grain run had 211.64 / 243.96 ms medians. These separate runs establish no large whole-proof improvement from row grain alone. In the new single diagnostic, the word flat fold takes 11.75 ms, versus 13.95 ms in the prior diagnostic, and the Add family takes 53.86 ms versus 56.27 ms. The fold still costs substantially more than the earlier 3.47 ms nested word fold. The current old Rs64 fold is 3.34 ms, but uses a different row/instance geometry. No vectorization or allocator cause is established by these wall times.

## Commitment-preparation attribution

The separate byte-identical diagnostic takes 219.24 ms old / 244.96 ms word; these are not the sampled medians. Its word commitment/OOD wrapper totals 69.45 ms, with the following measured nested scopes:

| Scope | Time |
|---|---:|
| Collect primary words into F64 stack | 2.632 ms |
| Resize to written-lane length | 19.752 ms |
| Complete base PCS commitment | 46.168 ms |
| Transcript/context setup and root absorption | 0.002 ms |
| Initial OOD sample | 0.874 ms |

The actual recorded resize geometry is length/capacity 3,145,729 / 3,145,729 before, length/capacity 3,211,264 / 6,291,458 after. Only 65,535 words were added to the logical length, while amortized vector growth doubled capacity. The previously unassigned preparation time is concentrated in the resize scope. That scope includes allocation, movement, initialization and allocator work; this trace does not subdivide those causes. The base PCS commitment itself is close to the old 45.28 ms commitment scope. No further PCS dependency spans are needed for this diagnosis.

The minimal next candidate is to reserve the public written-lane capacity before collecting primary words, so resize adds the same zero suffix without reallocating the collected stack. It leaves every word, key and proof unchanged. It should be validated and measured separately; this report does not claim its speedup.

[comparison.json](comparison.json) retains all inclusive/exclusive phase paths, public tracing fields, profiles and samples. [comparison-manifest.json](comparison-manifest.json) records exact libraries, commands, anchors and proof hashes. No additional native run was used to infer these findings.
