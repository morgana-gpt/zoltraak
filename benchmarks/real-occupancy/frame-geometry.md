# Exact frame geometry and the real-trace integration boundary

The reusable exporter now measures supplied original-RCS physical frames, including generated callees and provider frames. One unchanged retained nested-success recipe regenerated and passed the existing complete local/public-boundary validator under frozen runtime `74f7da4fa67f2c29d69c0b5fbdc71f8851c16675`. This is a constructed admitted message. It is not real block execution, a new proof, a proof-time estimate, or evidence of executable cross-transaction batching.

## What is reused and what was added

`Program::run_with` already accumulates actual generated ordinary and native callee frames, indexed by physical component. A second visit counter or execution engine would duplicate that mechanism. [program.rs:138–191](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/dsl/program.rs#L138-L191)

`PreparedGeometry::new(source,names)` prepares component metadata once; `collect(frames, Scan::CountsOnly | Scan::BooleanRetention)` checks the full directory and every physical width. It reports all source slots, including zero visits. The optional Boolean scan evaluates actual affine A/B/C values with three u64 scratch words and counts both whole retained rows and individually nonzero packs. It performs no admission or local-proof verification. [visit_geometry.rs:159–239](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/visit_geometry.rs#L159-L239), [visit_geometry.rs:242–274](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/visit_geometry.rs#L242-L274)

The retained-row predicate matches the production Rs64 whole-row filter: a row remains when any A/B/C pack is nonzero. A zero pack inside such a row is still part of its retained capacity. The exporter distinguishes that capacity from nonzero pack/lane counts. [layer.rs:248–274](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/verifier/prover/layer.rs#L248-L274)

Matrix counters are source occurrences before canonical duplicate combination and challenge compression, using the existing mixed word/bit `Projection` helper. Fixed distinguished Keccak receipts are separate; Keccak donor internal maps and native round tables are excluded. These are not a claim about runtime matrix memory. Declared row counts and source-support prefixes are separate. [visit_geometry.rs:105–148](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/visit_geometry.rs#L105-L148)

Two metadata getters expose raw kernel argument and output arities. `input_words()` is deliberately distinct from the physical witness width; `Kernel::start` continues to enforce the exact raw argument count. [execute.rs:163–181](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/dsl/execute.rs#L163-L181)

## Bounded validation and result

The standalone source-backed oracle passed 28 dense retention cases (counts 0/1/3/63/64/65/129, four data patterns), three Boolean/mixed/native matrix families checked against `SparseProgram::from_rcs`, two Keccak receipt checks and four malformed-input controls. It includes the private projection and bit evaluator directly from their checked source, rather than copied implementations. [geometry_oracle.rs:3–14](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/benchmarks/real-occupancy/geometry_oracle.rs#L3-L14), [geometry_oracle.rs:52–135](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/benchmarks/real-occupancy/geometry_oracle.rs#L52-L135)

The literal archived witness first failed the existing validator with `ComponentCheck / ProofRejected: witness frame width`. No frames were padded, repaired or relabelled; no geometry was exported from it. The archived frame layout is incompatible with this runtime. The follow-up used the exact retained plan, SHA256 `6e50fb1766ddbec4db6a74d2d963e2b06504b228092363604b0ceeeb0e9662e3`, without edits. The frozen `message_plan::execute` regenerated its frames and validated every piece, applied replacement keys, then validated the complete merged boundary. [message_plan.rs:69–127](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/message_plan.rs#L69-L127)

The exporter asserts agreement with the existing validator's visits, witness words and scalar Boolean-row counts before writing results. [geometry_oracle.rs:148–185](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/benchmarks/real-occupancy/geometry_oracle.rs#L148-L185)

| Quantity | Exact regenerated message |
|---|---:|
| Physical source slots / active / active Boolean | 897 / 108 / 93 |
| Total visits / maximum visits per component | 445 / 64 |
| Primary source words / bits | 14,928 / 955,392 |
| Scalar Boolean row evaluations | 293,098 |
| Nominal source-support row packs | 79,939 |
| Retained row packs after whole-row zero elision | 49,345 |
| All-zero row packs elided | 30,594 |
| Retained live-lane capacity / padded lane capacity | 204,588 / 3,158,080 |
| Retained live-lane occupancy | 6.478% |
| Retained packs from components with fewer than 64 visits | 48,702 (98.697%) |
| Actually nonzero ABC lanes | 150,962 |
| Boolean violations observed / native field rows / Mul256 visits | 0 / 0 / 0 |
| Distinguished Keccak calls | 17 |
| Explicit pre-canonical matrix-entry invocations | 3,282,751 |
| Additional fixed Keccak-receipt entry invocations | 54,417 |

Nominal occupancy is 293,098 / (64 × 79,939) = 5.729%. Retained occupancy uses the retained live capacity, not the original scalar-cell total: 204,588 / (64 × 49,345) = 6.478%. The latter is not the fraction of lanes containing a nonzero ABC value. No timing or whole-block forecast follows from these capacities.

The previous archived metadata had 14,958 source words. The unchanged recipe regenerated 14,928 under the current compiler; this is a layout change, not witness-word savings from any protocol change. The generated witness SHA256 is `8a147496252ca4ae436de38994a0699975a4b11e01e62445064ae7a3dfdd5c86`.

All 92 frozen library hashes and actual native/pclmul flags were checked. Runs used four native/four Rayon workers with a 24 GiB address-space cap, attached process groups and terminate/wait cleanup. No backend library, key, proof or transcript was rebuilt/generated. The standalone check compiled the exact exporter/validator/projection modules; it did not compile the new module export or the two kernel getters as part of a complete rcs crate. [geometry_run.py:31–62](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/benchmarks/real-occupancy/geometry_run.py#L31-L62), [geometry_run.py:79–131](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/benchmarks/real-occupancy/geometry_run.py#L79-L131)

Checked metadata is in [results/2026-12-18-frame-geometry](results/2026-12-18-frame-geometry). Raw artifacts stay outside Git at `/home/codex/work/evm-message-proof-artifacts/original-frame-geometry-plan-v1`; the earlier oracle/archive result is at `/home/codex/work/evm-message-proof-artifacts/original-frame-geometry-v2`. The initial compile failure was an external-module call to a private error constructor; the equivalent public constructor fixed that before the oracle ran. All processes were reaped.

Reproduce the same constructed-message extraction from the task worktree:

```sh
python3 benchmarks/real-occupancy/geometry_run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/word-chiplets/local-quadratic-native-v1/runtime-manifest.json \
  --source /home/codex/work/evm-message-proof-artifacts/journal-frontier/journal-frontier-circuits.json \
  --plan /home/codex/work/evm-message-proof-artifacts/journal-frontier/nested-success-frontier-plan.json \
  --output /ABSOLUTE/FRESH/OUTPUT
```

## Minimal integration with the checked host trace

The next adapter should emit exact `MessagePlan` kernel inputs and existing coordinator jobs, then call `message_plan::execute` and collect **its final frames**. A host trace selects/feeds the real source kernels; it must not supply a replacement interpreter or accept host results as private boundary authority. Recipe replacement keys already finalize provisional declaration frames, so counting every attempted piece would overcount. [message_plan.rs:16–57](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/message_plan.rs#L16-L57), [message_plan.rs:103–127](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/message_plan.rs#L103-L127)

| Gatherer boundary | Already available | Required before actual component frames can be claimed |
|---|---|---|
| Pure arithmetic / bitwise / stack | Opcode, PC, gas/height, top-17 before and immediate after | Select the actual source conformation and pass its exact raw ABI; execute the kernel and its pure callees; compare generated outputs to the host step. Top-17 covers stack operands, but is not a physical frame. |
| Control and dispatch | Host frame IDs, code/storage context, depth | Allocate one checked circuit owner/clock history and use canonical source control packing. A host frame ID or step sequence is not a circuit resource timestamp. |
| Memory / copy / hash / logs / return | Lengths, offsets, alignments and memory growth | Actual byte/word contents and predecessor records at the operation, with shared timestamps. Hash/length summaries cannot fill memory witnesses. Reuse existing CopyJob/HashJob and their generated worker/native frames. |
| SLOAD / SSTORE / accounts | Authenticated initial facts and committed transaction deltas | Current, original and warmness snapshots at each operation plus rollback-aware shared ledger. A final committed delta does not contain reverted child histories. |
| CALL / CREATE | Context and separate child-completion records | Compose actual child result/output and parent continuation. Immediate `step_end` may be suspension; it is not a completed call result. |
| Final metadata | Validated final physical frame directory | Run this collector once after full piece replacement/merge and complete validation. Per-transaction exports can be summed descriptively, but separate proofs do not realize cross-transaction row-pack occupancy. |

The checked host recorder provides the listed pre/post stack/control fields and explicitly records CALL/CREATE suspension separately from `call_end`. [host main.rs:175–202](https://github.com/morgana-gpt/zoltraak/blob/4e736dd973c4f780dc30dec723a01367eb853b2d/tools/rsp-offline-replay/src/main.rs#L175-L202), [host main.rs:205–230](https://github.com/morgana-gpt/zoltraak/blob/4e736dd973c4f780dc30dec723a01367eb853b2d/tools/rsp-offline-replay/src/main.rs#L205-L230)

The source control transport is nine words with gas32, height11 and paid-memory21 packed into one scalar; the legacy raw source tuple is eleven words. These cannot be inferred from `witness_words`. [control.rs:8–52](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/control.rs#L8-L52), [control.rs:75–97](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/control.rs#L75-L97)

The existing copy/hash jobs require actual timestamped MemoryWord records. This fixes the concrete missing host-data boundary without inventing values from output hashes. [copy.rs:11–55](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/copy.rs#L11-L55), [hash_slices.rs:11–22](https://github.com/morgana-gpt/zoltraak/blob/72c4e945019fc2181de0e6ff493e431c42c7d754/src/programs/evm/hash_slices.rs#L11-L22)
