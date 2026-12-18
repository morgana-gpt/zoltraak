# Pinned offline Shanghai reference replay

This standalone tool decodes and executes the 30 original transactions of RSP's Ethereum-mainnet block 18,884,864 using Revm 19.7.0 with `SpecId::SHANGHAI`. It produces host traces and execution receipts. It does not produce circuit witnesses, component visit counts, an IOP or a Zoltraak block proof. The source-first checkpoint was followed by a successful actual replay at `4e736dd973c4f780dc30dec723a01367eb853b2d`; compact evidence is in `benchmarks/real-transactions/rsp-host-replay-v1`.

The exact extracted bundle is 5,361,626 bytes, SHA256 `93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad`, originally imported at corpus checkpoint `5d6c7abfdd1d5d49a5b8658d9702cb8abcfe2ee5`. No chain parameters, signed bytes or fee caps are normalized/re-signed. All transactions are decoded from their raw EIP-2718 envelopes; exact re-encoding and transaction hashes must agree, signatures must have low s, and recovered senders must match the original body. Revm's normal nonce, chain, sender-code, balance, base-fee, fee-cap and beneficiary accounting remain enabled. There is no `transact_preverified`, dev feature, disabled check, SP1 or Reth dependency.

Revm's Cargo package records repository commit `0f035fe685576410f851bf035d321a021477bc84`; the [inspector callbacks](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/revm/src/inspector.rs#L33-L145) observe rather than replace execution. Alloy consensus 0.11.1 records `defec98195b290fa5d2439999d1ba5239e7da69f`; its [commitment helpers](https://github.com/alloy-rs/alloy/blob/defec98195b290fa5d2439999d1ba5239e7da69f/crates/consensus/src/proofs.rs#L16-L59) construct the ordered transaction/receipt/withdrawal tries. Cargo.lock pins the complete package checksums. Revm defaults are disabled; requested features are only `std,secp256k1`. Alloy's k256 feature handles signed-sender recovery; its [recovery routine normalizes s](https://github.com/alloy-rs/core/blob/79d0ef6e6a4331f5512957bb62a3018ad782b15d/crates/primitives/src/signature/primitive_sig.rs#L319-L330), so this tool explicitly rejects high-s signatures first. Optional packages in Cargo.lock/fetch do not mean those features are enabled in the build.

## Required independent parent audit

The binary requires the independently generated `authenticated-parent.json` with schema version 1, exact bundle hash and parent/target state-root claims. Each account includes explicit authenticated `exists`, nonce, balance, code hash, storage root, authenticated-empty-storage flag and exact cached slots. Source flags and the audit source commit are recorded, while every actual value/slot is compared against the original bundle. This sidecar is the output of a separate deterministic MPT/input audit; this binary does not authenticate an arbitrary JSON file merely because its flags are true. A future block verifier must execute the real raw-proof audit itself or bind its verified result.

Missing accounts, bytecode, storage slots and historical block hashes are errors. Only explicitly authenticated absence, authenticated empty storage, or state that execution itself created/reset permits an otherwise unlisted zero slot. Unknown addresses are never inferred absent. The database starts with only the authentic parent hash as historical block data. If execution requests another ancestor, report that exact missing hash and extend the independently authenticated input; do not default to zero or fetch RPC data.

State changes are committed after each original transaction, including fee-recipient updates. Withdrawals are applied afterward as amount × 1,000,000,000 wei. The tool checks executed block gas 4,266,500, the transaction trie, typed receipt trie, aggregate logs bloom and withdrawals trie. It compares the final supplied account/slot values and requires all modified accounts in that comparison. `final-account-changes.json` records every touched account's explicit existence, nonce, balance, code hash, storage reset and final written slots including zero, for independent authenticated-parent partial-trie reconstruction. This tool does **not** reconstruct the complete updated state trie or claim that sampled field comparisons alone authenticate the final state root. Header/base-fee and input MPT verification remain the separate input-audit gate.

## Bounded output

For each transaction, persist exact charged gas, capped refund gas, unused gas-limit difference, gross gas before refund, output bytes, logs, encoded receipt and recovered sender. Opcode/depth/call-target counts are aggregate host measurements, including reverted execution. Call event records retain the actual code/storage address, scheme, static flag, value and Shanghai native classification (addresses 1 through 9). Memory metadata records observed growth and the actual byte-offset alignment for memory operands. No full memory snapshot is copied.

Optional step records contain PC, opcode, gas, depth, memory size, stack height and top 17 stack words before/after the immediate opcode boundary, plus actual code/storage/caller/value/static context and a host frame ID. CALL/CREATE can suspend at that boundary; matching call-end records give actual child completion. Host frame IDs and step indices are not circuit resource clocks. The maximum is 100,000 records per transaction; default is zero. Call records are capped at 16,384 per transaction, with exact total starts retained. Aggregate opcode/target counters are not truncated. Reports label these host metrics separately from future family-gatherer/component visits. Execution errors retain the failed transaction's partial trace and prior completed transaction reports.

## Reproduce after source review/native window assignment

Fetch locked build dependencies once (`cargo fetch --locked --manifest-path tools/rsp-offline-replay/Cargo.toml`). The attached runner builds with four jobs, a 24 GiB address-space cap and no network, then executes. It hashes source/lock/binary/bundle/facts and reaps its entire child process group on interruption. Generated outputs and Cargo target files stay outside Git.

```sh
python3 tools/rsp-offline-replay/run.py \
  --bundle /home/codex/work/evm-message-proof-artifacts/real-transactions/pinned-v1/extracted/rsp-mainnet-18884864.json \
  --facts /home/codex/work/evm-message-proof-artifacts/block-path/input-audit-v1/authenticated-parent.json \
  --output /home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-replay-v1 \
  --target-dir /home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-build-v1
```

No generic fixture is silently substituted on failure. A successful host replay is a reference-execution/input-consistency milestone; the original component witness adapter and actual Zoltraak proof remain separate work.

## Next source-only instrumentation checkpoint

After the checked `4e736dd` replay, the source adds exact native input/output bytes up to 4,096 bytes per side (with explicit truncation flags) and a `state-delta-NN.json` for each committed transaction. Those changes have not yet been compiled or replayed. The original checked evidence and 288,527-step output remain unchanged.

Each delta has schema version 1, original bundle hash, transaction index/hash and the same lowercase `accounts` map shape as the final change set: `exists`, `nonce`, `balance`, `code_hash`, `storage_reset`, `storage_changes`, including zero writes. It includes irreversible nonce/prepayment and fee/refund changes from the actual Revm transaction, before the block's later withdrawals. Applying the deltas in order to the authenticated parent supports independent prefix-root reconstruction; it does not make a supplied prefix an authoritative circuit admission. In particular the prestate of transaction 29 must include transactions 0 through 28.
