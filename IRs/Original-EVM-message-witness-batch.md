# Sequential historical admitted-message witness controller

Status: source only; no all-message execution or proof is established by this
controller's publication. It drives the maintained original-component witness
generator, not an EVM interpreter. Each child must produce a fully validated
typed MessageClaim before its actual final allocator can feed the next child.
The namespace starts at 1 and messages are attempted in exact index order 0–29.

The fixed inputs are the corrected `1ed5e679…ba421` resolver export, its reviewed
guarded overlay `b97ccaaf…b7322`, guard manifest `ed630852…c469f`, and appended
ECRECOVER worker `c56dc2f6…dce7ff`. The source/export/guard relationship and
single worker 897 are checked; no controller field asserts fixed-key acceptance.
IDs 0–896 remain the original table. The strict, already checked provider batch
supplies exact per-message trie/code data and pinned host/resource input paths.
The public warmset is never altered here.

`message_prefix_run.py` accepts optional `--appended-worker` and
`--appended-worker-sha256`; no worker preserves its original897 route. A guarded
source additionally requires its explicit source/manifest pins. Both scripts
keep one attached process group, four native workers and bounded deadlines;
interruptions/timeouts terminate and reap the process group. The batch reserves
256 MiB for metadata and caps its one child at the remainder of 24 GiB. The driver
is compiled once. There is no Cargo/backend build.

The batch does not parse the large diagnostic report into memory. It reads the
small actual typed claim, matches it against the independent selected admission,
roots and public outcome, and stream-checks that the witness/plan arrays equal
the retained frames/steps. It derives counts, widths and words from the physical
frame table. Typed artifacts are emitted by the pinned Rust driver only after
`message_witness::validate`; host success/report flags are not an allocator
authority. A first failing child stops the batch with its logs and partial
manifest, preserving the last validated allocator and completed-prefix counts.

Example invocation (reviewed manifest hashes must be supplied explicitly):

```sh
python3 benchmarks/real-transactions/message_witness_batch_run.py \
  --runtime-manifest /home/codex/work/evm-message-proof-artifacts/block-path/message-runtime-v1/runtime-manifest.json \
  --source /home/codex/work/evm-message-proof-artifacts/block-path/corrected-guarded-source-v2/restricted-shanghai.json \
  --source-manifest /home/codex/work/evm-message-proof-artifacts/block-path/empty-property-source-v1/manifest.json \
  --source-manifest-sha256 REVIEWED_EXPORT_MANIFEST_SHA256 \
  --guard-manifest /home/codex/work/evm-message-proof-artifacts/block-path/corrected-guarded-source-v2/guard-manifest.json \
  --appended-worker /home/codex/work/evm-message-proof-artifacts/block-path/ecrecover-source-gate-v2/ecrecover-worker.json \
  --provider-batch-report /home/codex/work/evm-message-proof-artifacts/block-path/message-provider-batch-v1/batch-report.json \
  --provider-batch-report-sha256 REVIEWED_PROVIDER_BATCH_REPORT_SHA256 \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/message-witness-batch-v1
```

This generates conditional admitted-message witnesses only. It does not prove
transaction admission, signatures, preparation/fee transitions, or full block
validity. Native receipts remain explicit pending independent recovery checks.
It neither forecasts performance nor claims Osaka conformance from this
historical restricted-overlap run.

A retained prefix can be reused with `--resume-manifest` and its exact reviewed
`--resume-manifest-sha256`. The controller rehashes every retained artifact,
checks typed claims and complete physical arrays/counts against the same fixed
source/input inventory, and continues from the actual last allocator. This is
producer checkpoint recovery. The aggregate proof producer must still validate
all retained frames under the actual Program; a checkpoint flag never accepts
a proof or replaces local constraints.

The migrated EXP driver requires explicit selection of the new API runtime.
The runner pins manifest `7ca9da744985fc609aee706a8e3c717ef1ea870f66705b07e05ebf6421e52eb9`
and core commit `a2f4acc32abbbd20f17b0a5a070c1062bb5736a4`. The independent
fixed-key/old-proof gate passed and is pinned at manifest SHA
`0e8efdaec6375d553ceeeaef988569cd7c8412ccb858375bc45c5f7e82c3ecb5`.
The checker requires that exact evidence; the build manifest remains immutable
with its original build-time key-equivalence field. There is no arbitrary
runtime override or command-line switch that bypasses the gate. The old
`91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48`
identity remains valid only as archived producer provenance; it lacks the new
EXP recipe variant and cannot compile the migrated driver.

Retained witnesses may originate only from these two exact runtimes, under the
same b97 source, c56 worker and ed63 guard manifest. The checker pins the full
217-file source map, permits only the two reviewed b852 API-file changes, and
checks that the 91 dependency records remain identical. Resume preserves all
physical frame, typed claim, count and allocator checks, records each witness's
original runtime/source/executable hashes, and requires later validation under
the aggregate producer's actual fixed Program. Runtime equivalence never
substitutes for that validation or for a proof.

A stop caused by an omitted trie preimage can resume with a reviewed augmented
provider export for unstarted messages only. Both inventories must still cover
ordered indices0–29. Every completed selected-input record remains exact; all30
transaction hashes and bundle/facts/phases/trace/resource pins remain exact.
Only the unstarted suffix's trie-data and extraction-manifest files may change.
The checker compares their entire semantic contents, permits only added node
preimages plus source/helper/`node_export` provenance metadata, and preserves
every original node record. P/Q roots, claims, accounts, slots, code and original
provenance cannot change. The new report records both artifact identities and
the added digests. Failed/open outputs are never retained. This supplements
bytes available to the existing hash-checking trie components; it grants no
state or endpoint authority and requires the same actual Program validation.
