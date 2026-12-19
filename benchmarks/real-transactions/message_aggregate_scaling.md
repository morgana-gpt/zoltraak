This is a source-only derivative of the completed historical aggregate benchmark. It runs one complete, genuinely generated admitted-message witness inventory with the original single tiling and Rs64 at 4 and 24 workers. No build, proof, test or timing has been performed for these new files.

The driver keeps the guarded source whose SHA256 begins `b97`, appended worker `c56`, guard manifest `ed63`, raw audit source `1ed`, and existing verification key whose digest begins `177`. These abbreviations refer to exact values checked in the source. The runner accepts only the existing runtime manifest whose SHA256 begins `7ca`, and reviewed retained producer runtimes through the unchanged runtime checker. It does not enable a fork or authorize a new opcode/native family. Unsupported actual execution still fails at generation, local validation or proof verification.

Inputs and validation:

- `--target` plus its independently supplied SHA256 and `--bundle` use `block_input_identity.py`. The target specifies chain, height, block/parent hash labels, fork label, reference and transaction count. The complete bundle bytes and ordered original envelopes are pinned. This is data identity only; header hashing, envelope recovery and state authentication remain separate.
- `--phases` plus its independently supplied SHA256 must contain schema version 1, the same bundle SHA256, and the complete ordered `transactions`. Each entry has `index`, `transaction_hash`, `prepared_root`, `message_root` and `candidate_message.{admission,old_root,new_root,expected}`. These are independent public inputs, not reconstructed from private endpoint assertions.
- `--witness-batch-manifest` plus its independently supplied SHA256 must be complete. `messages`, `completed` and `selected_inputs` must cover the target's N transactions in order. The existing per-message witness/count/artifact schema is retained; no constant30, special native transaction indices or fixed run namespace is introduced.
- Every selected bundle/phase pin and retained input artifact is rechecked. The driver hash-checks the actual witness bytes, compares typed public fields to the independent phase, derives native obligations from typed receipts, checks physical worker visits/counts and the actual continuous allocator chain, then invokes unchanged `prepare_many`. Every local relation and typed boundary must close; manifest acceptance flags cannot replace this validation. Fees between message cuts are not assumed to make adjacent roots equal.

One driver executable is compiled against frozen libraries. The attached runner starts a separate process at 4 workers, reaps it, then starts one at 24 workers. Both use matching native pool, Rayon and OMP settings; effective native/Rayon sizes are checked. Each process builds its own identical source/key outside timing, runs one warmup and three untraced measured pack/prove/verify samples, then one separately subscribed diagnostic. Deadline, process-group termination, parent-death signal and total 24 GiB address-space budget remain explicit. No concurrent proof processes are started.

Each timed phase records wall milliseconds and Linux `CLOCK_PROCESS_CPUTIME_ID` milliseconds. Process CPU includes all process threads, so CPU/wall describes average CPU occupancy. Clock calls and nested timer bookkeeping are included; clock failure aborts. Load, source compilation, full witness validation/aggregation, geometry, key construction, verification and artifact IO are excluded from the primary pack+prove interval. Verification is reported separately. WG is external and is not assigned inferred elapsed time. Setup milliseconds remain separate for each mode.

Every sample and diagnostic must produce exactly the same proof/header within its mode. After both modes, the runner compares proof, header, statement, claims, typed native receipts, geometry, occupancy, component CSV and aggregate validation bytes across worker counts. A changed public gas summary must reject; a changed public native output must reject when native receipts exist. These are correctness checks of existing proof APIs, not new protocol constructions.

The diagnostic retains all singleton root spans and residual accounting. Inclusive IOP is the same traced prove interval minus its own commitment and PCS roots; the selected five IOP roots alone are not the complete IOP. No traced duration is subtracted from an untraced median. Primary medians for different phases are independent and must not be added. The comparison reports descriptive wall speedup and speedup/6 for 24 versus 4 workers, with a fixed 4-then-24 order; cache, scheduling and host effects are not randomized. Retained lane capacity is not a time bound or a forecast for new tiling.

The following is the command shape once actual larger-block inputs and a complete compatible witness inventory have been reviewed. Paths and the three variable-input SHA256 values must be supplied explicitly; none has a default:

```text
python benchmarks/real-transactions/message_aggregate_scaling_run.py \
  --runtime-manifest RUNTIME_7CA \
  --base RAW_1ED --guarded SOURCE_B97 --worker WORKER_C56 --guard-manifest GUARD_ED63 \
  --target REVIEWED_TARGET --target-sha256 TARGET_SHA256 --bundle EXACT_BUNDLE \
  --phases INDEPENDENT_PHASES --phases-sha256 PHASES_SHA256 \
  --witness-batch-manifest COMPLETE_WG_MANIFEST --witness-batch-manifest-sha256 WG_SHA256 \
  --output FRESH_EXTERNAL_HDD_DIRECTORY
```

Native receipt transport does not establish its recovery predicate. Header/fork compatibility, transaction admission, preparation, forward fees, system transitions, receipts/withdrawals, state root and native cryptography remain independent obligations. This admitted-message benchmark alone cannot claim full transaction, full block or Osaka validity.
