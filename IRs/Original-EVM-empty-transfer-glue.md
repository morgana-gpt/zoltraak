# Existing empty-code value-transfer glue

The new `message_empty_transfer.rs` runs only the existing
`helper_CALL_0xF1_entry_empty_transfer` body (original directory ID 308).
It introduces no circuit, fork selector, opcode/gas rule, warm-set policy or
resource provider. The fixed caller-selected source and its prior resolver
must establish those semantics. This is reusable existing-body glue, not an
Osaka completeness result. Existing successful ReturnFragment bytes remain
unchanged. This checkpoint is source-only, uncompiled and unexecuted.

## Exact API and conditional boundary

- `required_resources(resolved29, actual_head21) -> Result<Vec<ResourceKey>>`.
- `execute(program, names, resolved29, actual_head21, lookup_resource)` returns
  `EmptyTransferFragment {steps,frames,report,control,final_head,
  initial_resources,final_resources}`.

The input is the **actual** 43-word tag-29 emission from account resolution.
The supported domain is ordinary existing empty code, nonzero CALL value,
distinct sender/recipient and a successful funded depth domain. Delegation,
native destinations, new accounts, wrap-touch, static transfer and failure
are excluded. No packet is reconstructed from the host trace.

Preflight requests the parent depth (cold 0x104), reserved zero result slot,
current source and recipient kind-16 balance rows, recipient metadata key 2,
and six coupled cleared journal cells: namespaces 8/9/10 at `head.top` and
`head.top+1`. Missing cells require the driver's genuine demand-24 / cursor-23
declaration path before execution. No absent active history becomes zero.
The target exists bit is 1, so the third journal append is inactive; its exact
receive/send pair must cancel before the helper accepts any resource change.

| Raw input positions | Source |
|---|---|
| 0–41 | Actual `resolved29[1..]` |
| 42–43 | Current parent depth and timestamp |
| 44–48 | Current source balance and timestamp |
| 49–68 | Inactive raw ABI advice, canonical zero; no resource assertion |
| 69 | Actual head top |
| 70–75 | Current recipient balance and timestamp, metadata timestamp |
| 76–111 | Source-ignored reserved undo-value advice |
| 112–113 | Genuine coupled timestamps for the two append triples |
| 114–118 | Inactive third-triple/touch advice, canonical zero |
| 119 | Actual incoming head frontier |

The actual kernel and local relations run before acceptance. Every noncanceled
resource read must match a supplied current tuple, every active output must
have the exact operation timestamp, and input/output key sets must coincide.
The two append triples retain their real stamps, and all ten active histories
are checked; the genuine metadata pair remains unchanged. Exact compact parent
hot control and the outgoing head are checked against source-derived fields.
No allocator 27, child lease 25, halt 16, copy request or invented STOP is used.
The kernel directly writes result 1 and restores the parent with post-lookup
gas plus the value stipend, except that its existing cached-fault rule clears
gas. The caller still owns prior preparation/resolution and full message closure.

This matches the existing
[entry fields/guards:92–209](https://github.com/morgana-gpt/zoltraak/blob/03091869846450ab8a3186ac11fc8dc52374af7f/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L92-L209),
[direct empty completion:218–244](https://github.com/morgana-gpt/zoltraak/blob/03091869846450ab8a3186ac11fc8dc52374af7f/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L218-L244)
and [actual balance/undo ports:259–286](https://github.com/morgana-gpt/zoltraak/blob/03091869846450ab8a3186ac11fc8dc52374af7f/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L259-L286).
The surrounding resolver must independently supply genuine empty-handle
properties; no property-7/owner-0 row is inferred from an empty code hash.

## Historical Shanghai regression inventory

This inventory is solely the previously pinned RSP mainnet block 18,884,864,
executed under historical Shanghai. It is not an Osaka block/coverage dataset.
All 328 observed child completions succeeded: 269 Return and 59 Stop. There
are no captured child REVERT or exceptional completions, so no unused rollback
helper was implemented. Fourteen children execute zero opcodes at nonnative
empty-code recipients; all are nonzero value CALLs, have empty input/output,
return all forwarded gas, and have observed recipient nonce > 0.

`empty-transfer-sites.json` records the exact origin, addresses/value and gas,
transaction hash, host frame and hash-pinned trace/resource files for every
site. Its SHA256 is `9e8daa9b1549c597d9c5df41852ac3b4bd80d6665ff5176218fb6dc53fdc84ca`.
These observations identify the workload; they authorize no circuit history.

| Tx index | Child host frame | Origin sequence | Origin PC |
|---:|---:|---:|---:|
| 1 | 24 | 7361 | 11833 |
| 3 | 11 | 11252 | 712 |
| 4 | 8 | 9005 | 712 |
| 5 | 11 | 7125 | 712 |
| 6 | 8 | 6750 | 712 |
| 7 | 8 | 8817 | 712 |
| 8 | 10 | 5453 | 1463 |
| 10 | 13 | 5458 | 1463 |
| 11 | 8 | 6731 | 712 |
| 12 | 10 | 5510 | 1463 |
| 15 | 17 | 11674 | 1017 |
| 19 | 13 | 5764 | 1463 |
| 24 | 27 | 36212 | 1267 |
| 28 | 13 | 5866 | 21568 |

The other two zero-opcode children are the separately handled successful
ECRECOVER calls in tx16/22. Root tx29 is an empty-code message, not a child.

For a future failed child, the existing source has the real failure route:
halt 16 + lease 25 + current saved context/head → failure body 284 → rollback
request 9 and pending 26 → actual rollback completion 8 → join 285 → copy 17/7
and its real resume. REVERT preserves its returned view/unused gas; exception
requires zero gas/view; neither merges the failed child refund into the parent.
The source binds the actual saved mark and uses the rollback completion clock,
not the earlier halt clock. See
[failure and rollback join:127–170](https://github.com/morgana-gpt/zoltraak/blob/03091869846450ab8a3186ac11fc8dc52374af7f/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L127-L170).
That route remains a separate implementation/generation obligation when an
actual target fixture needs it; no successful ReturnFragment bypass is allowed.
