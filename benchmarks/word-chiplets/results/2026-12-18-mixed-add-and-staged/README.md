# The exact skewed mixed fixture: composed versus explicit stages

Explicit stages cut the current skewed word proof from **424.67 ms to 218.59 ms** (48.5%), with complete verification falling from **12.32 ms to 8.17 ms**. All stages remain authenticated. The previous matched old-RCS/Rs64 skewed median was 182.37 ms in the earlier run; the staged result is still approximately 19.9% above that separate-run control. This is an improvement, not parity or a new automatic schedule.

| Opening mode | Median complete proof | Range | Median verification | Salt-1 proof bytes |
|---|---:|---:|---:|---:|
| Direct composed, public identity fallback | 424.67 ms | 398.12–435.78 ms | 12.32 ms | 206,792 |
| T2 → M → T1 → ordinary PCS, native bypass | 218.59 ms | 189.83–219.81 ms | 8.17 ms | 209,376 |

Eight complete sampled proofs verify. Both separately traced proofs match their sampled streams. The direct salt-1 proof matches the retained prior mixed-fixture proof. Six actual complete proofs with wrong ADD, AND or nonce values reject. No compile or proof control failed.

## Unchanged work and proof scope

This uses the same exact accepted runtime `7780152c65e3ca9e463449ac5ff0710b1a0b9e7c`, 262,144 ADD plus 262,144 AND invocations and the identical skewed frames/counts/entry receipt from the prior comparison. Each family has counts `[196608, 517×4, 516×123]`. Both modes commit the same 1,572,865 primary words, and use the same base commitment/OOD, full-E permutation challenges, two authenticated K lanes, arithmetic local checks and final PCS configuration. Only the [already-keyed opening mode](https://github.com/morgana-gpt/zoltraak/blob/e6407bba462194dc1b8d1a5fb9b40791c91cb4cb/benchmarks/word-chiplets/mixed_add_and.rs#L242-L248) changes. The source arithmetic does not change, and there is no new protocol implementation in this experiment.

ADD/AND are whole additive local claims and pay the packed ring frontier. The independently bound ordinary permutation claims use the [existing native bypass](https://github.com/morgana-gpt/zoltraak/blob/e6407bba462194dc1b8d1a5fb9b40791c91cb4cb/src/word_chiplets/protocol.rs#L378-L391). The ring frontier fixes its raw values before fresh transport weights. T2 then reduces to a canonical image evaluation; the sparse matrix stage reduces to a projected source evaluation, including affine constants and live masks; T1 reduces that to one committed-word evaluation. Both tilings are present. No witness-size verifier hint is supplied, and no verifier fallback between proof formats is allowed. This remains an arithmetic bag with a nonce receipt, not an EVM execution or call-tree proof.

## Where costs move

| Measured median scope | Direct | Staged |
|---|---:|---:|
| Public batching / transport preparation and reductions | 87.16 ms | 98.93 ms |
| Complete final opening | 259.02 ms | 46.02 ms |

The direct diagnostic localizes its preparation to 60.67 ms dense chiplet weights, 17.24 ms primary adjoint and 5.55 ms coefficient descriptor construction. Calling the entire 87 ms descriptor construction would be incorrect. The direct identity PCS diagnostic has 195.87 ms inclusive fold-round time, containing projection work; nested span totals must not be added together.

| Staged transport subphase, measured median | Time |
|---|---:|
| Extra local ring frontier | 52.40 ms |
| T2 piece preparation | 0.38 ms |
| T2 rounds | 27.80 ms |
| Visit projection | 10.99 ms |
| Matrix coefficients / rounds | 0.06 / 0.11 ms |
| T1 piece preparation / rounds | 0.21 / 6.65 ms |

The frontier is still an extra pass after local arithmetic. Native and ring operation-checking rounds are not fused. The matrix is negligible here; the remaining large staged costs are the frontier, T2 and visit projection. Independently aggregated medians must not be summed to reconstruct a sampled total. The separately traced outer times are 424.31 / 222.27 ms, not the medians in the first table.

## Geometry, materialization and verifier limits

Direct composition produces three source-word additive maps per arithmetic T2 visit tile: 3 × 520 = 1,560 maps. It chooses 32,768 identity columns plus the OOD column, with a 33,555,456-byte A payload. Its identity route also materializes primary coefficients after dense chiplet weights and the adjoint.

Staging closes with two ordinary PCS point terms and a 2,048-byte A payload. It retains the public 1,041 primary tiles, 521 secondary tiles including the receipt, 1,154 matrix nonzeros and 769 projected source words. The image representation stores only actual live prefixes and segments, totaling 2,097,154 image words; it does not allocate a component × maximum-visits rectangle. The image handoff has 30 coordinates, the projected source handoff 29 and the final compact word point 21.

| Staged buffer accounting | Bytes |
|---|---:|
| Frontier prefix capacities | 33,554,432 |
| Image prefix capacities after the first binding | 17,158,080 |
| T2 field-capacity bound | 25,182,848 |
| Projected matrix input pairs | 24,608 |
| T1 packed prefix and public piece capacities | 12,732,728 |
| T1 field-capacity bound | 18,874,432 |

These are phase-local recorded capacities or the explicitly labeled bounds, not simultaneous process peaks. Combined-process peak RSS is 356,240 KiB (347.89 MiB), with both keys retained; it is not a separately isolated peak for each mode. The prior single-condition composed process peaked at 396,772 KiB, but that separate execution is context rather than an isolated mode ablation.

Verification still traverses public tile descriptions and matrix entries: approximately eight arithmetic port evaluations over 260 visit tiles per family, plus the paired receipt terms; the matrix has 1,154 entries and T1 has 1,041 tiles. Scalar handoffs do not establish logarithmic verifier cost for an arbitrary public program. Staging removes the composed tile × source-word × 64-Frobenius map expansion, while keeping public-plan evaluation explicit.

## Reproduction and next boundary

System allocator, observed four native plus four Rayon workers, unchanged rate/grinding settings and the pinned 125-bit round-by-round target with 128-bit challenge fields. One warmup plus three fresh deterministic salts per mode; order alternates. Shared input generation and key preparation are outside outer proof timers, while packing and return-scope cleanup are included. The process has a 24 GiB address-space cap.

Run `mixed_staged_run.py ACCEPTED_RUNTIME_MANIFEST RETAINED_DIRECT_ANCHOR FRESH_OUTPUT`. [manifest.json](manifest.json) freezes all sources/libraries/commands/proof hashes; [comparison.json](comparison.json) contains samples, complete phase profiles, capacities and diagnostic paths; [summary.json](summary.json) indexes medians and geometry. Local proofs/binaries are retained at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/mixed-add-and-staged-v1`.

The smallest validated implementation boundary is manual selection of the existing keyed staged-native-bypass mode for this fixture. No threshold or default was changed. Before another rewrite, split the remaining 52 ms frontier into preparation, first response/binding and later rounds, preserving proof bytes. The current evidence does not justify tuning the 0.11 ms matrix stage or claiming that arbitrary composed maps can simply be merged by primary visit tile.
