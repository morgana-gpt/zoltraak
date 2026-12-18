# RCS-only runtime build for the additive EXP recipe API

Status: controller source only. It does not build dependencies, regenerate EVM
source, establish key equivalence or claim a new proof.

`build_exp_message_runtime.py` requires the exact409 frozen runtime manifest
SHA91fd and all92 existing library hashes. The source-root core file set must
match its217-file map. Every source hash must remain identical except
`exponentiation.rs` and `message_plan.rs`, whose bytes are pinned to the reviewed
b852 API leaf. Cargo/dependency tree objects and91 hardlinked library hashes
must remain unchanged. The old RCS library/runtime is never replaced.

The new build copies the parent rustc argument vector and package environment.
Only the real compiler path, source root, metadata/output and dependency
hardlink paths are relocated. It runs two short actual compiler probes and one
RCS rlib compilation, serially in attached process groups. Probe output must be
byte-identical to the pinned parent version/config logs; the actual rustc binary
hash is recorded. All three invocations have deadlines, parent-death signaling,
process-group termination and reaping, four worker settings and24GiB total
address-space cap. Parent artifacts are read-only.

The fresh manifest records the actual integration commit, every core source
hash, reviewed API exceptions, old-parent SHA, exact new command/environment,
compiler provenance,91 unchanged dependencies and new RCS hash/metadata. Its
`compiled_key_equivalence_checked` stays false: the separate b97+c56 source/key
comparison must pass before that conclusion or any performance claim.

```sh
python3 benchmarks/real-transactions/build_exp_message_runtime.py \
  --source-root /home/codex/work/lean-agents/block-message-accounting \
  --source-commit ACTUAL_COMMITTED_ROOT_SHA \
  --parent-runtime-manifest /home/codex/work/evm-message-proof-artifacts/block-path/message-runtime-v1/runtime-manifest.json \
  --rustc /home/codex/.rustup/toolchains/1.98.1-x86_64-unknown-linux-gnu/bin/rustc \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/message-runtime-exp-v1
```

Source admission was checked against the parent map without executing rustc:
all217 hashes match under exactly the two reviewed substitutions. Controller
syntax was checked; no build or native proof was run during authoring.
