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

The attached runner compiles only this driver against the exact frozen409
runtime, uses four workers within24GiB, and enforces compile/proof deadlines and
process-group cleanup. It accepts an explicit final witness-manifest SHA; its
default proof deadline is1800seconds and can be bounded up to7200seconds.

```sh
python3 benchmarks/real-transactions/message_batch_proof_run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/block-path/message-runtime-v1/runtime-manifest.json \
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
