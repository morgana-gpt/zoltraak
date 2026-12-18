# Repeated-map implementation gate

A bounded map-only implementation change passes the arithmetic and complete-proof gates. **It has not been benchmarked; this report makes no speedup or adoption claim.** The original repeated-block runtime and matched results remain frozen as the baseline.

The candidate is [14fece9515081d3c776b71140f4c426b01efb9a0](https://github.com/morgana-gpt/zoltraak/commit/14fece9515081d3c776b71140f4c426b01efb9a0). Its changes are:

- [Zero/unit and K-scalar multiplication paths](https://github.com/morgana-gpt/zoltraak/blob/14fece9515081d3c776b71140f4c426b01efb9a0/src/word_chiplets/repeated_map.rs#L162-L200). Native F128 values multiply K coefficients with `mul_base`; genuinely full-E coefficients retain full extension multiplication.
- [Zero affine constants are skipped in the adjoint](https://github.com/morgana-gpt/zoltraak/blob/14fece9515081d3c776b71140f4c426b01efb9a0/src/word_chiplets/repeated_map.rs#L226-L248).
- [A row's final port buffer is resolved once](https://github.com/morgana-gpt/zoltraak/blob/14fece9515081d3c776b71140f4c426b01efb9a0/src/word_chiplets/repeated_map.rs#L393-L425) when its entire public visit range fits. General rows crossing segment boundaries retain the exact per-address fallback. Empty segments, zero visits and overlapping writes retain their existing behavior. Zero rows do not write, and unit word coefficients directly copy/XOR the word.

The map descriptor, admission, key/domain, local proof engines, Phi weights, challenge order and existing closing protocol do not change. Reordering map additions is exact XOR in characteristic two. The baseline's dense image weights and full-primary closing tables are still present.

| Gate | Outcome |
| --- | --- |
| Native and portable independent dense/off-cube oracle | Both pass |
| Apply / adjoint / off-cube MLE cases per oracle | 12 / 12 / 12 |
| Exact paired-K / segmented-output cases per oracle | 12 |
| Explicit segment-boundary, zero/unit/nonunit cases | 5 |
| Boolean-coordinate and sparse-high-address MLE controls | 6 + 1 |
| Malformed public maps | 11 rejected per oracle |
| Repeated complete valid / generated false proofs | 28 accept / 14 reject |
| Malformed / cross-mode / incompatible / changed-key controls | 100 / 2 / 5 / 4 reject |
| Retained repeated valid and false streams | All 42 byte-identical |
| Retained staged short / large / legacy anchors | 20 / 4 / 2 byte-identical |
| Retained fused / BE / LE and side-17 streams | 63 / 18 / 12 byte-identical |
| No-prover consumer feature check | Passes in 2.09 seconds |

The new boundary cases exercise whole-row fast paths, rows crossing multiple segment ends, empty segments, constant-only and zero rows, unit and nonunit K coefficients, full-E input/adjoint weights, zero target stride with cancelling overlapping writes, and a dead row at the one-past-end address. The reference explicitly expands the tiny map into ordinary dense matrix entries; it does not call the implementation's row/segment logic.

The release build took 56.59 seconds with the same four-job native settings. All 92 actual libraries are frozen in [runtime-manifest.json](runtime-manifest.json). [validation.json](validation.json) records native/portable oracle commands and results, retained-stream counts and verifier-feature scope; [controls.json](controls.json) retains complete-proof commands and hashes. The portable feature check is compilation only; no portable full-proof execution is claimed.

Canonical local artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/repeated-map-fast-v1`. The gate uses the [published repeated proof controller](https://github.com/morgana-gpt/zoltraak/blob/eab13044470145e7543aa366c832547135fbb80b/benchmarks/word-chiplets/repeated_blocks_check_run.py#L1-L100) against the candidate manifest, then compares all repeated proof files with the frozen original gate. Proof bytes and binaries remain outside Git. No additional timing run was started for this report.
