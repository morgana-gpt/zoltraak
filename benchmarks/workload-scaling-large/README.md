# Larger closed-workload caller

This is the frozen adapted e16 caller with only its two maximum-copy bounds and matching diagnostic changed from 512 to 2,048. `caller-cap-only.patch` records the complete caller change. The copied `support/profile.rs` and `support/rusage.rs` are unchanged. The original frozen sources and executables remain at their original paths.

The intended panel is `512,1024,1536,2048`, with three rotated measured rounds and the existing one-copy cold warmup. It repeats independent closed, reset-workload messages under one fixed key. Summed gas is not one transaction's gas and this is not a transaction-throughput benchmark. The original negative changes public packet tag 89 to 88; it does not independently change a semantic root or output. `baseline_commit` in the caller's legacy JSON remains historical metadata; `build-manifest.json` identifies the actual linked runtime.

The caller links against the final root runtime at local commit `1bb30176777c0132a928adb5bb238407be60c51b`, using the exact native dependencies and profile in `/home/codex/work/lean/.local/integrated-final-prover/manifest.json`. That runtime commit was not yet published when source preparation began. There is no Cargo rebuild, library change, source-program change, key change, profile change, or proof-parameter change. A separate explicit `parallel` matrix mode matches the maintained EVM CLI; it changes evaluation scheduling only.

The adjacent `geometry.json` and [feasibility note](../../IRs/Prover-larger-workload-feasibility.md) derive count/address/PCS admission and explicit large-array sizes. These are source-level checks, not execution of the larger panel. In particular, memory estimates are not a proven process upper bound.

Only the parent coordinator runs the panel. Before doing so it checks host `MemAvailable`, excludes competing proof jobs, and applies a 24 GiB address-space ceiling. On 64-bit Linux, the shell setting is `ulimit -v 25165824` (KiB). Run in a subshell so this does not change the collaboration shell. The memory ceiling is an operational guard; a limit failure is an outcome to retain, not a reason to silently change parameters. A minimal invocation shape is:

```sh
(
  ulimit -v 25165824
  RCS_BOOLEAN_MATRIX_EVALUATION=parallel /path/from/build-manifest/candidate-native \
    SOURCE WITNESS INDEPENDENT_CLAIM OUTPUT_DIR prove 512,1024,1536,2048 3
)
```

Key preparation, source compilation, witness cloning/packing and claim construction remain outside each proving timer, exactly as in the retained caller. The process keeps all requested packed witnesses and setup state resident; process high-water marks therefore are not per-case RSS. Per-proof rusage deltas and all phase spans remain enabled. The source preserves full integer permutation closure, fixed key identity, cloned-frame invariants, count/public-address checks, verification, and the existing rejection checks.

Preparation itself performs no key setup, packing, coordinator validation, or proof. The only permitted executable preparation is one `rustc` link against the frozen runtime after the coordinator releases its timing window. `build-manifest.json` records that command, inputs and resulting executable when ready. No large source catalogue or generated witness is included here.
