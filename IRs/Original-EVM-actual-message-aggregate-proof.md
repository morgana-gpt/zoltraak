# Aggregate proof source for actual saved message witnesses

Status: the actual all-30 aggregate proof and benchmark pass. The driver
requires a complete ordered 0–29 witness manifest and every hash-pinned
MessageWitness file. [Recorded proof and metrics](../benchmarks/real-transactions/message-aggregate-all30-v1/README.md).

[The aggregate producer](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/message_batch_proof.rs#L1-L36) consumes the genuine physical witnesses directly; it
does not replay recipes, regather the host trace or construct a synthetic gate
workload. It pins the corrected raw export, guarded execution source, guard
manifest and appended ECRECOVER worker. It checks all 855 original raw ABI/gate
prefixes and the unchanged 42-definition Rust tail, then compiles the fixed
898-definition program. It checks every actual claim against the indexed
independent message cut/public outcome, checks continuous allocator endpoints
starting at 1, and calls the production `message_proof::prepare_many`.

The aggregate has 912 components, one entry and only the first/final allocator
endpoints external. The two actual native visits/typed public receipts remain
mandatory independent recovery obligations. The proof uses the production old
single-tiling Boolean Rs64 path: one fixed key and final verification for each proof.
Changed final gas and changed native output statements must reject. The driver
saves proof, statement, header, claims, receipts, validation, original visit
counts and scoped timing/word/row metrics. Nominal source row visits are not
retained row-pack counts or a throughput estimate.

The attached runner compiles only this driver against the exact reviewed EXP
API runtime, uses four workers within 24 GiB, and enforces compile/proof deadlines and
process-group cleanup. It accepts an explicit final witness-manifest SHA; its
default proof deadline is 1,800 seconds and can be bounded up to 7,200 seconds.

```sh
python3 benchmarks/real-transactions/message_batch_proof_run.py --benchmark \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/block-path/message-exp-runtime-v1/runtime-manifest.json \
  --base /home/codex/work/evm-message-proof-artifacts/block-path/empty-property-source-v1/empty-property-circuits.json \
  --guarded /home/codex/work/evm-message-proof-artifacts/block-path/corrected-guarded-source-v2/restricted-shanghai.json \
  --worker /home/codex/work/evm-message-proof-artifacts/block-path/ecrecover-source-gate-v2/ecrecover-worker.json \
  --guard-manifest /home/codex/work/evm-message-proof-artifacts/block-path/corrected-guarded-source-v2/guard-manifest.json \
  --boundaries /home/codex/work/evm-message-proof-artifacts/block-path/message-boundaries-v1/message-boundaries.json \
  --witness-batch-manifest /home/codex/work/evm-message-proof-artifacts/block-path/message-witness-batch-v5/manifest.json \
  --witness-batch-manifest-sha256 30fdc7264fffdaf1d4c0e130e5d4b6bc1fc690ccc83c0a3d0640ba643af91bdb \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/message-aggregate-benchmark-reproduction-v1
```

The proved relation remains conditional admitted-message execution. It does not
prove transaction admission, preparation/fee transitions between cuts, full block
acceptance or Osaka conformance from the historical restricted source.

The full fixed program digest and source/worker/guard hashes must match the
independently checked verifier policy. The runtime policy pins the
separate key/old-proof compatibility evidence; it does not alter the immutable
runtime build manifest. Native recovery remains pending even after a final
aggregate verifier accepts. The [separate actual outer gate](../benchmarks/real-transactions/outer-all30-v1/README.md) now discharges those two obligations.

The producer borrows the final `prepared.bridge.source()` and all 912 physical
frame lists for `PreparedGeometry` with `Scan::BooleanRetention`. It creates no
extra aggregate frame table. Source validation, geometry evaluation and JSON/CSV
serialization finish outside the pack/prove timers. `geometry.json` retains the
full existing geometry schema; `components.csv` has one row per actual component,
including inactive components, helpers/providers, the entry and public transport
components. Columns include actual ID/name/visits, witness words/bits, declared
and supported Boolean rows, retained rows/packs, nonzero packs/lanes, live/padded
lanes, native rows, all eight matrix channels, port slots/words, Keccak visits
and wide products. Matrix terms are source entries before canonical combination;
they include affine constants and port projections. Implicit fixed Keccak receipt
support is separate, and these counters do not expand its native internal work.

`occupancy.json` weights cold-tail shares by retained Boolean row-pack capacity,
not by the number of component definitions. Capacity is the sum of retained
whole rows times ceil(visits/64), including zero packs inside a retained row.
Nonzero ABC packs and lanes are separate counters. Cumulative thresholds mean
0 < visits ≤ 1, 4, 16, 64; strict visits < 64 is also reported. Live-lane capacity counts
all actual visits of retained rows, including zero ABC lanes. Padding counts only
unused lanes at the final pack; a zero denominator gives null rather than a
fabricated utilization. These are measurements of this physical batch, not a
model of unexecuted components or a full-block performance forecast.

Add `--benchmark` to the runner invocation only after the genuine all 30 witness
manifest exists. It builds one key, then runs one warmup and three unsubscribed
complete pack+prove samples, verifying each. One further traced diagnostic must
verify and preserve the exact proof and header bytes. Primary medians exclude
the warmup and diagnostic. All inputs and witnesses are identical; there are no
new salts, synthetic rows, duplicate WG executions or independent-process claims.
The default remains one untraced correctness proof with geometry output.

Setup reports source compilation, saved-witness loading, `prepare_many` validation,
geometry and key time separately. WG is external: the runner preserves the actual
serial-controller run metadata and does not infer missing WG duration counters.
Packing, prove-after-pack and verification have distinct timers. The diagnostic
uses existing spans for commitment, PCS and the five IOP roots. It includes every
singleton root once and reports the raw remainder as traced whole time minus
all root spans, retaining unspanned stack conversion/drop/OOD work. The inclusive
non-commit/non-PCS budget is computed only within that same traced call. Nested
PCS/ring-switch or common-layer stages are never added again to root totals;
traced stages are never subtracted from an untraced median. Existing full path
and field profiles are saved for diagnosis. No producer/protocol code changes.

The actual all-30 run now establishes the recorded geometry and timing values.
It does not compare a new tiling method or establish a counterfactual speedup.
The [current overview](Full-block-next-steps.md) separates the measured baseline
from general Osaka coverage and formal semantic-refinement obligations.
