# Checked resource advice for the actual30-transaction block

One cached build, one resource capture and the exact comparator passed over all30 transactions of Ethereum mainnet Shanghai block18,884,864. Revm remains the sole execution engine. These are host observations, not original-RCS component visits, circuit clocks, a completed resource ledger or a block proof.

| Captured/checkable item | Count |
|---|---:|
| Resource-step records joined to full v2 operands | 19,109 |
| Aligned memory operand ranges | 17,681 |
| SLOAD / SSTORE observations | 864 / 321 |
| Cold-before SLOAD / SSTORE | 312 / 6 |
| Warm-before SLOAD / SSTORE | 552 / 315 |
| Storage before-images from journal / immutable tx-entry snapshot | 867 / 318 |
| Changed SSTORE values | 321 |
| Call starts / completions / parent resumptions | 358 / 358 / 328 |
| Total sidecar event records | 20,153 |
| Unique immutable blob bytes, summed per transaction | 458,847 |
| Largest individual blob | 23,719 bytes |
| Unavailable optional CALL-account snapshots | 0 |

All execution outcomes, receipts, logs, raw pre-cap refund counters, strict-database reads and other report fields match the checked raw-refund replay after removing only measured times. All30 transaction state deltas and the final-account-change file are byte-identical. The separate full v2 trace supplies independent sequence/frame/PC/opcode and top17 operand values.

The comparator checks actual operand offsets/lengths; MLOAD results; exact MSTORE/MSTORE8 writes; calldata/code/returndata copy bytes and zero-padding; unchanged aligned neighbors; readonly hash/log/return and immediate CALL ranges; SLOAD/SSTORE address/key/new/current/original values; and exact child calldata, completion output and unchanged parent output tail. No assertion was weakened after capture. [Comparator:30–275](https://github.com/morgana-gpt/zoltraak/blob/c45aaa3ad56f78629e471a66092344b3bb9b8c7d/tools/rsp-offline-replay/check_resource_advice.py#L30-L275)

The observer accepts only immutable interpreter/journal references. Uncached original storage values come from an immutable transaction-entry copy of the strict authenticated database, following its existing known-slot/empty-base rules. No database load, account warming, journal mutation or execution-flag override occurs. Deferred fault checks do not demand bytes for unexecuted accesses; SLOAD/SSTORE host accesses preceding a late gas failure still require observations. CALL's raw completion output and next-parent-step memory insertion remain distinct. [Observer:85–192](https://github.com/morgana-gpt/zoltraak/blob/c45aaa3ad56f78629e471a66092344b3bb9b8c7d/tools/rsp-offline-replay/src/resource_advice.rs#L85-L192), [Observer:337–383](https://github.com/morgana-gpt/zoltraak/blob/c45aaa3ad56f78629e471a66092344b3bb9b8c7d/tools/rsp-offline-replay/src/resource_advice.rs#L337-L383)

Explicit capture limits were1MiB per aligned range/blob,64MiB unique bytes and200,000 records per transaction. Overflow or required missing data fails capture; it is not silently truncated or defaulted to zero. None occurred. The actual sidecars occupy23,670,917 JSON bytes, mainly repeated field names; the reported458,847-byte total counts unique blob contents within each transaction, not proof size.

The successful attached session47474 exited0 and was reaped before extraction. It used four workers, a24GiB cap, the unchanged cached dependency graph and empty Rustflags matching the checked host build. The runtime integration source was `b130fdabaa6ee1776f2253265a7c6ac0d9969eae`; all tool-file hashes match published source `c45aaa3ad56f78629e471a66092344b3bb9b8c7d`. An earlier compile stopped on a borrowed tuple pattern before any replay; the one-line correction was reviewed before this successful attempt. This is not a timing benchmark.

Raw sidecars/blobs remain outside Git at `/home/codex/work/evm-message-proof-artifacts/block-path/rsp-resource-capture-v1`. This directory publishes only [summary](summary.json), [per-transaction counts](per-transaction.csv), exact [comparison results](resource-comparison.json) and [run/source provenance](run-provenance.json). The next missing implementation is a component-input gatherer and shared circuit history ledger that drives the existing witness kernels/coordinators and closes an actual message; opcode/resource observations alone do not supply those frames.
