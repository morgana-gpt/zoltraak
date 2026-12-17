# Measured larger closed-workload scaling

For this fixed workload and build, doubling, tripling and quadrupling the 512-copy workload needed 1.857×, 2.966× and 3.856× median proving time. All 13 retained proofs were accepted by the harness, each rejected its changed public coordinate, and the three measured proofs at each size are byte-identical. The 512-copy proofs and public endpoints also match the earlier final-runtime run exactly. This is a four-point measurement, without a global asymptotic claim.

| Copies | Summed execution gas | Median proving time (ms) | Full measured range (ms) | Ratio to 512 | Proof bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 512 | 7,551,488 | 711.344 | 706.208–942.985 | 1.000× | 284,353 |
| 1,024 | 15,102,976 | 1,321.193 | 1,309.655–1,545.570 | 1.857× | 307,521 |
| 1,536 | 22,654,464 | 2,109.950 | 2,031.943–2,132.578 | 2.966× | 290,801 |
| 2,048 | 30,205,952 | 2,743.195 | 2,740.623–2,867.294 | 3.856× | 319,281 |

Every range retains all three samples, including the first 512-copy result of 942.985 ms. The separate one-copy cold warmup was 823.371 ms and is excluded from these medians. Setup/source compilation (5.227 s), key preparation (20.252 s), witness packing, the pre-proof buffer clone, verification and audit are outside the proving timer. Sizes rotate across three rounds. [Retained timer and rejection checks](https://github.com/morgana-gpt/zoltraak/blob/3859db5cbc99547bf17c48fd2698c93284e207cb/benchmarks/workload-scaling-large/evm_workload_scaling.rs#L343-L385).

The input is repeated independent closed, reset-workload messages, with the existing run/allocator origins repeated, one entry anchor, and fresh public row addresses. Summed gas is the sum of the independent copies; this is neither one larger EVM transaction, a block, nor transaction throughput. The underlying message uses an admitted ordinary contract with nested execution and authenticated state/output boundaries. No RCS component, program identity, key, profile or proof parameter was changed for this panel. The only new caller behavior is the reviewed 512→2,048 cap extension. [Exact cap-only patch](https://github.com/morgana-gpt/zoltraak/blob/3859db5cbc99547bf17c48fd2698c93284e207cb/benchmarks/workload-scaling-large/caller-cap-only.patch#L1-L28), [clone and address construction](https://github.com/morgana-gpt/zoltraak/blob/3859db5cbc99547bf17c48fd2698c93284e207cb/benchmarks/workload-scaling-large/evm_workload_scaling.rs#L36-L85).

| Copies | Source Boolean rows | Native Keccak calls / 256-call blocks | Instance bits | PCS log | Packed words | Tiles |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 512 | 150,066,176 | 8,704 / 34 | 15 | 23 | 8,014,337 | 419 |
| 1,024 | 300,132,352 | 17,408 / 68 | 16 | 24 | 16,028,673 | 419 |
| 1,536 | 450,198,528 | 26,112 / 102 | 17 | 25 | 24,043,009 | 793 |
| 2,048 | 600,264,704 | 34,816 / 136 | 17 | 25 | 32,057,345 | 419 |

The PCS size steps are 23, 24, 25 and 25. The non-power-of-two 1,536-copy count has 793 tiles versus 419 for the power-of-two counts. Proof bytes are not monotone in copy count. These are observed geometry differences, not isolated causal explanations for timing. The exact word totals and source bounds match the earlier [feasibility review](Prover-larger-workload-feasibility.md).

| Copies | Fixed matrix median (ms) | Common quadratic layer median (ms) | Keccak prefix median (ms) | PCS opening median (ms) |
| ---: | ---: | ---: | ---: | ---: |
| 512 | 34.671 | 391.647 | 36.003 | 99.894 |
| 1,024 | 35.587 | 811.067 | 44.845 | 182.276 |
| 1,536 | 35.040 | 1,353.436 | 56.978 | 275.685 |
| 2,048 | 35.685 | 1,868.089 | 68.881 | 317.900 |

The fixed matrix span remains about 35 ms: its per-size medians range 34.671–35.685 ms, with the full twelve-sample range 34.005–36.423 ms. The common quadratic layer, Keccak work and PCS opening grow over this panel. Spans are nested and overlapping, so this table is not an additive cost breakdown. The Keccak prefix span covers rounds 11 through 1; the base round is included in the common layer. Complete samples and every recorded span, including CPU/fault/context-switch data, are retained in the data folder.

The run manifest records a 24 GiB RLIMIT_AS address-space ceiling, a minimum MemAvailable gate of 32 GiB, and 53,959,920 KiB available before launch. All sizes completed. Peak cumulative process RSS was 8,377,564 KiB (7.989 GiB); all four packed workloads, source/key state and allocator history share this process. This is not per-case RSS, not measured address-space usage, and not a universal memory bound. No major page faults were recorded in the per-proof resource deltas. Packed witness cloning is excluded from these deltas. [Buffer retention](https://github.com/morgana-gpt/zoltraak/blob/3859db5cbc99547bf17c48fd2698c93284e207cb/benchmarks/workload-scaling-large/evm_workload_scaling.rs#L258-L321), [clone/timing boundary](https://github.com/morgana-gpt/zoltraak/blob/3859db5cbc99547bf17c48fd2698c93284e207cb/benchmarks/workload-scaling-large/evm_workload_scaling.rs#L354-L385).

The runtime is published commit 1bb30176777c0132a928adb5bb238407be60c51b, and the caller is published commit 3859db5cbc99547bf17c48fd2698c93284e207cb. The caller links against the frozen native runtime with `-C target-cpu=native`; matrix evaluation is explicitly `parallel`, matching the EVM CLI. The report records 24 backend threads and the separate environment setting `RAYON_NUM_THREADS=48`. The ordinary Boolean profile is x_max = 24, y_max = 24, z_max = 16, chunk_bits = 8; inverse-rate log is 1 and protocol version is 14. Program identity remains `404627eb1e0ca3a9d2a62dc3fd4a17d915c8bea74ed5e8ebb57cdd598a6d911f` (985 source components plus 13 boundary components). The report field `baseline_commit: 1ac228...` is an unchanged historical driver label; the actual build manifests identify 1bb3017.

A separate read-only audit checked all 13 saved proof sizes and hashes, all retained acceptance/rejection flags, equality of the report/stdout/runs/stderr evidence, four statements reconstructed from the independent typed claim and base frame counts, and all recorded counts, rows, terms, ports, native Keccak calls and PCS geometry. It replayed all four headers exactly, conditional on their inferred local Boolean/native view partitions, which agree across sizes. It did not regenerate a compiled key. All 22 unique recorded build inputs still match their frozen bytes; the cap-only caller relation also remains exact. The new 512-copy statement/header and all three proof hashes match the prior final-1bb original panel; the one-copy warmup hash matches too.

This audit invokes no compiler, packer, witness executor, key setup, prover or verifier. Acceptance is retained harness evidence rather than fresh cryptographic verification by the auditor. Repeated raw frames are not serialized: the caller checks exact clone/address invariants and integer multiset closure; this audit reconstructs public statements and metadata instead of decoding hidden proof values. The negative changes only the first public packet tag 89→88, not an independently changed semantic root/output. Three samples per size, one workload, one host/build and one fixed key do not establish general scaling or throughput.

Raw report/runs/stdout/stderr, run/build manifests, independent claim, audit recipe/results, all proof and endpoint hashes, complete timing ranges and phase samples are published under `benchmarks/workload-scaling-large/measured/`. Actual proof/statement/header files remain at `/home/codex/work/evm-message-proof-artifacts/final-large-scaling/proofs/`; frozen prior artifacts and the caller were not changed. `SHA256SUMS` binds the published evidence.
