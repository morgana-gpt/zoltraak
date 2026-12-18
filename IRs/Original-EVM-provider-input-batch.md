# Serial historical provider-input preparation

`benchmarks/real-transactions/run_message_trie_inputs.py` is a reusable serial
controller for all 30 already pinned messages from historical mainnet block
18,884,864. It only invokes the unchanged strict indexed Python extractor.
It does not execute EVM bytecode, generate circuit witnesses, load RCS/prover
libraries, produce proofs or measure occupancy. It is not Osaka validation.
This checkpoint is source-only: the controller has not run.

## Fixed boundary and output checks

The exact producer is
[message_trie_inputs.py:31–121](https://github.com/morgana-gpt/zoltraak/blob/03091869846450ab8a3186ac11fc8dc52374af7f/benchmarks/real-transactions/message_trie_inputs.py#L31-L121),
SHA256 `b8d7c515f6d2e9fb2c3f054badd4f6666a8fe162dd505fa808bc2079df2b81c6`.
It independently reconstructs each ordered prior settled prefix and the actual
Sᵢ/Pᵢ/Qᵢ/Sᵢ₊₁ cut. The controller does not reimplement that arithmetic or weaken
any assertion. Existing extractor, manifest, fixture, claim and successful
message helpers remain byte-for-byte unchanged.

Before creating a child, preflight verifies:

- The exact pin manifest, all extractor dependencies and the dynamically
  imported byte-oriented Keccak reference source.
- The bundle, authenticated parent facts, phase directory and all 30 selected
  delta/resource/full-trace files. Prior deltas use the same fixed phase pins.
- The hash of the existing RCS runtime manifest and public original RCS JSON.
  These two files are provenance metadata only; no native library is loaded.

Each child gets the original explicit index, selected files and prior-delta
directory, with a fresh per-message output path. The controller rechecks the
source hashes before/after each child, then verifies child exit status, output
hash/byte count, all roots, exact independent candidate claim, complete input
provenance, helper-source coverage and prefix-check extent. A mismatch stops
the batch without retrying or changing limits/assertions.

Runtime metadata pin is `91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48`
for core `40975fb1eab0be883f924073c25b926482462bd1`. Public original JSON pin is
`7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`.
The controller hashes large files in streaming chunks. Source commit/file hashes,
Python version/executable hash and all declared paths are recorded explicitly.

## Bounded process ownership

Only one extraction child exists at a time. Default limits are 180 seconds per
message and 7,200 seconds for the batch. Explicit flags permit at most 900 seconds
per child and 7,200 seconds per batch; no automatic expansion occurs. The
configured total address-space budget is at most 24 GiB: reserve 256 MiB for
the metadata-only parent and give the remainder to the one child. Worker
environment variables are limited to 4; extraction itself remains serial.

The child is attached to the controller and logged on HDD. SIGINT, SIGTERM,
KeyboardInterrupt, timeout or failure causes process-group terminate/wait,
then kill/wait if required. Cancellation is masked only across launch/handle
registration, so it cannot lose a newly created child. Linux parent-death
signaling protects the child if the controller is killed. Repeated cancellation
is ignored only during mandatory cleanup. The runner never reports completion
before its child is reaped.

## Exact invocation after source review

From the published task worktree, root may run:

```sh
python3 /home/codex/work/lean-agents/message-input-batch/benchmarks/real-transactions/run_message_trie_inputs.py \
  --bundle /home/codex/work/evm-message-proof-artifacts/real-transactions/pinned-v1/extracted/rsp-mainnet-18884864.json \
  --facts /home/codex/work/evm-message-proof-artifacts/block-path/input-audit-v1/authenticated-parent.json \
  --phases /home/codex/work/evm-message-proof-artifacts/block-path/message-boundaries-v1/message-boundaries.json \
  --deltas-dir /home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-refunds-v1 \
  --resources-dir /home/codex/work/evm-message-proof-artifacts/block-path/rsp-resource-capture-v1 \
  --traces-dir /home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-replay-v2 \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/message-provider-batch-v1
```

Output must be fresh and below the external artifact root. `batch-inputs.json`
pins the source/input graph; `batch-report.json` is atomically updated after
launch/completion/failure. `transaction-00` through `transaction-29` hold each
producer's original schema-v2 data and manifest; logs stay in `logs/`.
The runner preserves the first failure, completed prefix and child logs.
It writes no raw provider data or generated artifacts to Git.

## Scope

A passed batch would establish only that the fixed strict input-data producer
completed for all 30 selected historical reference inputs and matched its pinned
phase/root contracts. It would not turn host deltas into execution proofs or
authenticate private RAM/KV endpoints. Actual source frames, complete message
closure, continuous allocator ownership, native receipts, enclosing admission,
fees/system rules and block proof remain separate obligations. No timing or
full-block proof claim is attached to this runner.
