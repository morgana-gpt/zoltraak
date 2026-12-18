# Exact native receipts and ordered transaction deltas

One cached Revm build/replay of source `5fdf0a3f2a8f11dae50384b67522c88264f2376e` passed for the same pinned Shanghai block 18,884,864 and independently authenticated parent inputs. This revision records all **30 committed transaction deltas** and the exact **two ECRECOVER inputs/outputs**, without copying the already retained full step trace. [Delta construction](https://github.com/morgana-gpt/zoltraak/blob/5fdf0a3f2a8f11dae50384b67522c88264f2376e/tools/rsp-offline-replay/src/main.rs#L138-L154), [native byte recording](https://github.com/morgana-gpt/zoltraak/blob/5fdf0a3f2a8f11dae50384b67522c88264f2376e/tools/rsp-offline-replay/src/main.rs#L237-L254).

The comparison script asserts every transaction's signed hash/sender, nonce/caps, raw typed receipt, charged/refund/gross gas, output bytes, logs and aggregate opcode/depth/call/memory metrics are exact against accepted full-step replay v2. Total charged gas remains **4,266,500** and total observed opcode steps remain **288,527**. Step arrays are deliberately empty in this revision. The raw final change set is byte-identical, SHA256 `ee0ad6ec670b3f2fe61f0b1626039d98727198eafd50bfbb397c47f94f4eea9f`.

| Transaction | Native address | Input bytes | Output bytes | Truncated |
|---|---|---:|---:|---|
| 16 | 1, ECRECOVER | 128 | 32 | No |
| 22 | 1, ECRECOVER | 128 | 32 | No |

`native-receipts.json` retains exact input/output bytes and matching host frame, gas/result and transaction hash. `summary.json` pins the binary/source/inputs and all 30 transaction/delta files. Raw outputs remain outside Git at `/home/codex/work/evm-message-proof-artifacts/block-path/rsp-host-deltas-v1`; the previous `rsp-host-replay-v2` full-step evidence is unchanged.

Each delta includes actual irreversible nonce/prepayment, execution, refund and proposer-fee changes for one full transaction. It precedes the block's later withdrawals. These deltas allow independent reconstruction of the true ordered settled prefix, including the fee recipient's balance before transaction 29. A settled prefix root is neither a post-prepayment message root nor an independently anchored chain commitment. Circuit admission and message witness generation remain separate.

Session **47688** exited 0, all attached children were reaped and the native slot was released. This is host reference execution/instrumentation, not circuit component visits, an IOP, a full-block proof or a performance measurement. Reproduce the compact evidence with `tools/rsp-offline-replay/summarize_deltas.py ACCEPTED_FULL_STEP_DIR DELTA_REPLAY_DIR FRESH_OUTPUT_DIR` after the bounded replay.
