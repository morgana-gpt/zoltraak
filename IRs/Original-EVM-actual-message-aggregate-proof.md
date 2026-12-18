# Aggregate proof source for actual saved message witnesses

Status: authored source only. The driver refuses to run until the serial
witness controller has a complete ordered0–29 manifest and every pinned actual
MessageWitness file exists. Publishing this source does not establish a proof.

`message_batch_proof.rs` consumes the genuine physical witnesses directly; it
does not replay recipes, regather the host trace or construct a synthetic gate
workload. It pins corrected base1ed, guardedb97, guarded manifested63 and workerc56,
checks all855 original raw ABI/gate prefixes and the unchanged42 Rust tail, and
compiles the fixed898 program. It checks every actual claim against the indexed
independent message cut/public outcome, checks continuous allocator endpoints
starting1, and calls the production `message_proof::prepare_many`.

The aggregate has912 components, one entry and only the first/final allocator
endpoints external. The two actual native visits/typed public receipts remain
mandatory independent recovery obligations. The proof uses the production old
single-tiling BooleanRs64 path: one key, one pack/prove and final verification.
Changed final gas and changed native output statements must reject. The driver
saves proof, statement, header, claims, receipts, validation, original visit
counts and scoped timing/word/row metrics. Nominal source row visits are not
retained row-pack counts or a throughput estimate.

The attached runner compiles only this driver against the exact reviewed EXP
API runtime7ca/corea2, uses four workers within24GiB, and enforces compile/proof deadlines and
process-group cleanup. It accepts an explicit final witness-manifest SHA; its
default proof deadline is1800seconds and can be bounded up to7200seconds.

```sh
python3 benchmarks/real-transactions/message_batch_proof_run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/block-path/message-exp-runtime-v1/runtime-manifest.json \
  --base /home/codex/work/evm-message-proof-artifacts/block-path/empty-property-source-v1/empty-property-circuits.json \
  --guarded /home/codex/work/evm-message-proof-artifacts/block-path/corrected-guarded-source-v2/restricted-shanghai.json \
  --worker /home/codex/work/evm-message-proof-artifacts/block-path/ecrecover-source-gate-v2/ecrecover-worker.json \
  --guard-manifest /home/codex/work/evm-message-proof-artifacts/block-path/corrected-guarded-source-v2/guard-manifest.json \
  --boundaries /home/codex/work/evm-message-proof-artifacts/block-path/message-boundaries-v1/message-boundaries.json \
  --witness-batch-manifest /home/codex/work/evm-message-proof-artifacts/block-path/message-witness-batch-v1/manifest.json \
  --witness-batch-manifest-sha256 REVIEWED_COMPLETE_WITNESS_MANIFEST_SHA256 \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/message-aggregate-proof-v1
```

The proved relation remains conditional admitted-message execution. It does not
prove transaction admission, preparation/fee transitions between cuts, full block
acceptance or Osaka conformance from the historical restricted source.

The fixed program digest must be the independently checked key177, with the
same b97 source/c56 worker and ed63 guard manifest. The runtime policy pins the
separate key/old-proof compatibility evidence; it does not alter the immutable
runtime build manifest. Native recovery remains pending even after a final
aggregate verifier accepts.

The producer borrows the final `prepared.bridge.source()` and all912 physical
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
0 < visits ≤1,4,16,64; strict visits<64 is also reported. Live-lane capacity counts
all actual visits of retained rows, including zero ABC lanes. Padding counts only
unused lanes at the final pack; a zero denominator gives null rather than a
fabricated utilization. These are measurements of this physical batch, not a
model of unexecuted components or a full-block performance forecast.

Add `--benchmark` to the runner invocation only after the genuine all30 witness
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

This metrics source is uncompiled/unrun at publication. No all30 proof, geometry
values, timings, improvement or speedup are established by its publication.
