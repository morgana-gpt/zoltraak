# Word identity-basis fallback: exact proof stream, remaining latency gap

The identity basis caps the direct opening's internal basis by stack size and removes the remaining multi-second ragged regression. All retained proof bytes remain unchanged. It is still slower than earlier dense-opening samples on fragmented mocks; this bounded check does not establish that source fragmentation is solved or select a new default.

| Retained salt-one fixture | Ungrouped, ms | Shared-map diagnostic, ms | Identity/sparse diagnostic, ms | Selected basis |
|---|---:|---:|---:|---|
| Equal 4,096, few big | 41.82 | 36.89 | 37.07 | Sparse |
| Equal 4,096, many tiny | 3,422.85 | 317.32 | 66.78 | Identity |
| Equal 65,536, few big | 98.76 | 91.35 | 90.33 | Sparse |
| Equal 65,536, many tiny | 3,576.17 | 323.14 | 205.50 | Identity |
| Field dominant 65,536, many tiny | 7,148.86 | 5,555.40 | 273.88 | Identity |
| Single nonoverflowing Add 65,536 | 39.99 | 49.01 | 45.35 | Sparse |

These are single diagnostic observations of exactly the same retained proof stream per row, not matched warmup/repeat medians. Whole outer prover time includes return-scope cleanup. The scopes are the canonical mixed arithmetic mock and the separate earlier nonoverflowing Add with a receipt, not full EVM execution. All runtime/challenge/security parameters, inputs, target, verifier coefficient MLE and OOD batching remain unchanged. Sparse few-big behavior is preserved.

## Representation and allocation bound

For a lane l and word address t within the lane, use K_t(x) = 1 when x = t and zero otherwise. The [initial matrix entry A(l,t)](https://github.com/morgana-gpt/leanVM/blob/e1fb7dc2f668d6dd0fb61b26a77d9f5a0216d392/crates/experimental_prover/pcs/src/stack_open/basis.rs#L645-L683) is the exact public pulled-back coefficient for that primary word. Projecting a K-valued witness onto this basis copies its words; lifting the final folded coefficient row returns those coefficients. The already-bound OOD point remains one separate factored column. There is no preliminary full-stack sumcheck.

The [selection](https://github.com/morgana-gpt/zoltraak/blob/59d83417014ab5473506fa2f7241f8eb3e8e83b6/src/word_chiplets/word_opening.rs#L148-L180) compares public point/group geometry against `lane_words + 1`; it does not inspect committed witness words or coefficient values. The prover obtains coefficients from the existing exact dense matrix adjoint, keeping K coefficients outside additive maps and accounting for affine constants exactly. The verifier continues to check the original transparent coefficient MLE with the same direct-opening format. The proof-byte equality is checked for both sparse and identity selections.

| Identity case | Input additive maps | Identity columns | Total scalar columns | Initial A payload |
|---|---:|---:|---:|---:|
| Equal 4,096, many tiny | 1,792 | 1,024 | 1,025 | 1.001 MiB |
| Equal 65,536, many tiny | 1,792 | 16,384 | 16,385 | 16.001 MiB |
| Field dominant 65,536, many tiny | 3,584 | 16,384 | 16,385 | 16.001 MiB |

There are 64 lane rows and one OOD column. The large ragged case previously required 338.251 MiB for A even after shared-map grouping. These values describe one internal matrix, not peak process memory. Maximum child RSS for this bounded run was about 254.4 MiB under the same 24 GiB address-space cap; this is not a matched peak-memory comparison with the earlier full suite.

## Remaining work visible in the diagnostic

| Stage | Equal small, many tiny | Equal large, many tiny | Field dominant large, many tiny |
|---|---:|---:|---:|
| Descriptor, selection, dense weights and adjoint | 27.86 ms | 50.05 ms | 101.39 ms |
| Final claim preparation | 1.27 ms | 1.71 ms | 32.23 ms |
| Direct PCS opening | 30.59 ms | 116.88 ms | 100.70 ms |
| Return-scope cleanup beyond internal total | 0.87 ms | 4.63 ms | 7.27 ms |

These stage observations expose substantial remaining preparation and PCS overhead. The implementation currently prepares the factored descriptor before deciding to use the identity basis and repeats some public geometry work. It therefore retains costs that the selected backend does not need. The table does not isolate their exact shares or attribute all remaining time to one source. A warmed homogeneous comparison and finer stage attribution are the next measurements; no larger sweep or default switch followed this check.

## Validation and artifacts

The independent harness passes 729 mathematical/full-opening checks and 22 rejection controls. The added controls include actual identity proofs with a false target and with altered coefficients plus a correspondingly altered target, checked against the original verifier functional. Forced identity and sparse proofs are byte-identical on the empty/ragged/nonunit-coefficient geometry cases. Six retained complete factored proofs and one old-backend complete proof also remain byte-identical and verify.

Runtime source is `59d83417014ab5473506fa2f7241f8eb3e8e83b6`, pinned to PCS fork `e1fb7dc2f668d6dd0fb61b26a77d9f5a0216d392`. Exact frozen libraries, commands, cap and worker settings are in [manifest.json](manifest.json). Full profiles, cleanup observations and retained proof hashes are in [result.json](result.json); control output is in [math-full.log](math-full.log). The unchanged ungrouped [canonical comparison](../2026-12-18-factored-distribution/README.md) retains the original three-round medians and all 48 valid/48 malformed controls.
