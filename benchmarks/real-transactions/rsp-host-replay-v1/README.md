# Actual RSP Shanghai host replay

All 30 original signed transactions of Ethereum-mainnet block 18,884,864 executed in order under Shanghai using pinned Revm 19.7.0. The run recovered all 30 low-s signatures from the original canonical raw envelopes, retained normal nonce/chain/sender-code/balance/cap/base-fee checks, and committed the actual fee-recipient and execution state between transactions. Aggregate charged gas is exactly **4,266,500**; the transaction trie, typed receipt trie, logs bloom and 16-withdrawal trie match the original block. All supplied final account/storage values also match. The exact implementation is [main.rs:306–449](https://github.com/morgana-gpt/zoltraak/blob/4e736dd973c4f780dc30dec723a01367eb853b2d/tools/rsp-offline-replay/src/main.rs#L306-L449).

This is **host reference replay**, not a Zoltraak component witness, IOP, signed-block proof or gas/s benchmark. The host consumes the separately verified parent MPT/code/header audit and emits a complete account/storage change set for independent updated-root reconstruction. This tool's sampled final-field comparisons alone do not reconstruct the final root. It uses no RPC or missing-state zero fallback.

| Actual host work | Count |
|---|---:|
| Opcode steps, including reverted execution | 288,527 |
| Distinct opcode byte values | 125 |
| Call/create starts, including 30 root calls | 358 |
| Native calls | 2 ECRECOVER calls, address 1, transactions 16 and 22 |
| Final touched accounts | 99 |
| Final storage-write keys, including zero writes | 191 |
| Deleted accounts / storage resets | 0 / 0 |
| Truncated step or call records | 0 |

Transaction 0 alone has 4,821 opcode steps and 13 call starts, charged gas 139,116, capped refund 5,600 and gross pre-refund gas 144,716. Its sender nonce/fee/account prefix is real. Transaction 29 is an empty-code transfer from the block fee recipient; its prestate must include the preceding fee/execution prefix, rather than reuse the parent account balance.

`transactions.csv`, `opcodes.csv`, `opcodes-by-transaction.csv`, `call-targets.csv`, `native-calls.csv` and `memory-alignments.csv` are source-derived summaries. `summary.json` pins source/lock/binary/input/facts and every retained transaction file. The full 288,527 step records remain outside Git at `/home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-replay-v2`; the final change set is `final-account-changes.json`, SHA256 `ee0ad6ec670b3f2fe61f0b1626039d98727198eafd50bfbb397c47f94f4eea9f`.

Build retry session 96039 compiled all dependencies and executed the 30 transactions, then exposed an address-key checksum/lowercase comparison bug at the final coverage guard. Its retained failed report is not overwritten. Published fix `4e736dd973c4f780dc30dec723a01367eb853b2d` normalizes address keys. Corrected session **51506** exited 0, and all attached children were reaped. The corrected run's 7,438.264 ms wall includes full inspection and large JSON serialization; it is a single instrumented host run, not prover performance or a repeated timing estimate.

The original source profile remains Shanghai; this run does not establish compatibility of the fixed later-fork original component library. Actual ECRECOVER visits expose one native implementation/binding gap for that library. The trace revision stores native input/output lengths and output hashes, not their raw bytes; memory snapshots, intermediate storage state and circuit history clocks are also separate gatherer work. Host opcode frequencies cannot be converted directly into component occupancy. Reproduce with the standalone tool and `summarize.py`; generated proof/trace binaries and the upstream archive are not vendored.
