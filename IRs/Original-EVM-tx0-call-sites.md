# Actual tx0 CALL-family frontend generalization

All 12 sites use the existing 74-word `call_resolve_target` and 120-word
`call_entry_plain` ABIs unchanged. Every actual target is warm, existing,
ordinary and nonempty; explicit value is zero, memory is already paid, all
children enter successfully, and all code properties are zero. This is an
independent source/data map, not a new execution or proof. No driver changed.
The 12 include the already reached sequence 65 baseline; 11 later sites remain.

Inputs are the retained full tx0 trace SHA256
`798e2f59f704d97289d2599e1a44f728c64d40d66bcdbdc6e338dfea163c3fdb`,
resource advice `b4a341df3a5621eaa54aeb575955f0d99e5ff59ad19601e62c626cd077e246c8`
and P0/Q0 input data `242eed96bd2f8c60c07e0f03aae5d6c21715bc44dec20575be5cb23c5350b412`
under `/home/codex/work/evm-message-proof-artifacts/block-path/`.
Their paths are respectively `rsp-host-replay-v2/transaction-00.json`,
`rsp-resource-capture-v1/resource-advice-00.json` and
`tx0-trie-inputs-v1/tx0-trie-inputs.json`.
The existing v6 first-entry report SHA256
`582b4fd6d080ef3597eac284c900f20ae54c445b9e5a4c50026dc9ad7a8d3823`
also has all six generated namespace 7/key 0 property words zero. These data
are comparison targets; they do not supply current KV/ROM authority or owners.

## Identities and exact sites

All code hashes below are the unchanged P0/Q0 identities. Resolve handles from
the actual generated catalogue map, not from these aliases or host frame IDs.

| Alias | Address | Code bytes | Code hash |
|---|---|---:|---|
| R | `0x00000000009e50a7ddb7a7b0e2ee6604fd120e49` | 16,660 | `0x2e2111d9c42890b07b77a82716799868cd43c652c03051fd15eba9d2272ae2c6` |
| W | `0xc02aaa39b223fe8d0a0e5c4f27ead9083c756cc2` | 3,124 | `0xd0a06b12ac47863b5c7be4185c2deaad1c61557033f56c7d4ea74429cbb25e23` |
| A | `0xcb2286d9471cc185281c4f763d34a962ed212962` | 9,079 | `0xcd82e2d9daddbf51cbce8d5429a0996e16fc670c4056566f19cf8864ad45a746` |
| B | `0xc5be99a02c6857f9eac67bbce58df5572498f40c` | 11,293 | `0x5b83bdbcc56b2e630f2807bbadd2b0c21619108066b92a58de081261089e9ce5` |
| P | `0xd46ba6d942050d489dbd938a2c909a5d5039a161` | 2,269 | `0xf74669def838d4f085b394f7892fa8f014fb7ed7558b760b288692b1cc3ca054` |
| I | `0xd0e3f82ab04b983c05263cf3bf52481fbaa435b1` | 6,229 | `0xec01e9f4bb8099df1b15c0c2b6e1fd795484681553981e77b34285b923fbc578` |

Host edges and byte offsets are advice identities. `0/0` output means no copy;
the unused stack output offset is ignored/canonicalized by the source.
Warmth below was checked on the resource-step **before** row for the actual
operand target, not the post-lookup call-start account snapshot.

| Sequence / host edge | Scheme | Code target | Child storage / CALLER | Child static | Input offset/length | Output offset/length | Parent paid bytes | Child gas / retained |
|---|---|---|---|---|---|---|---:|---:|
| 65: 0→1 | CALL | W | W / R | false | 0/68 | 0/0 | 96 | 124,526 / 1,976 |
| 388: 0→2 | CALL | A | A / R | false | 0/164 | 0/0 | 192 | 115,561 / 1,834 |
| 863: 2→3 | CALL | P | P / A | false | 292/68 | 0/0 | 416 | 108,819 / 1,727 |
| 983: 3→4 | DELEGATECALL | I | P / A | false | 0/68 | 0/0 | 96 | 106,392 / 1,688 |
| 1440: 2→5 | STATICCALL | W | W / A | true | 356/36 | 356/32 | 416 | 98,548 / 1,564 |
| 1627: 2→6 | STATICCALL | P | P / A | true | 356/36 | 356/32 | 416 | 97,599 / 1,549 |
| 1747: 6→7 | DELEGATECALL | I | P / A | true | 0/36 | 0/0 | 96 | 95,350 / 1,513 |
| 2773: 0→8 | CALL | B | B / R | false | 0/164 | 0/0 | 192 | 82,234 / 1,305 |
| 3201: 8→9 | CALL | W | W / B | false | 292/68 | 0/0 | 416 | 76,151 / 1,208 |
| 3609: 8→10 | STATICCALL | W | W / B | true | 356/36 | 356/32 | 416 | 69,562 / 1,104 |
| 3790: 8→11 | STATICCALL | P | P / B | true | 356/36 | 356/32 | 416 | 68,631 / 1,089 |
| 3910: 11→12 | DELEGATECALL | I | P / B | true | 0/36 | 0/0 | 96 | 66,835 / 1,060 |

All CALL-time parent memory sizes are unchanged. All requested gas values hit
the EIP-150 cap after the 100 warm-access charge; no value price, new-account
price or stipend applies. Four output copies start at 356 mod 32 = 4 and span
parent RAM words 11 and 12. They must use real copy fragments, not an aligned
one-word replacement. All three DELEGATECALLs inherit apparent value 0; this
is read from the real parent CALLVALUE cell, not inferred from “no transfer.”

## Minimal scheduler changes, existing source relations

1. **Recognize every actual family event.** Replace the root 0 / first sequence 65 /
   literal 0xf1 frontend conditions with mapped current host frame and dispatch
   0xf1/0xf4/0xfa. Match one call_start by origin sequence, PC, opcode and host frame,
   plus parent_host_frame_id. Bind actual packet on channel 28 opcode to current dispatch;
   retain its exact run/ticket/frame/code/clock and success checks. The current
   first-call filters are visible in
   [observer:356–400](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/benchmarks/real-transactions/tx0_entry_prefix.rs#L356-L400).
2. **Use the existing six-argument prepare for 0xf4/0xfa.** CALL uses seven stack
   arguments; 0xf4/0xfa use six and the source supplies literal explicit amount 0.
   All 12 choose a within-paid conformation. No new preparation body is needed:
   [family selection:28–40](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/CallOpcodes.lean#L28-L40),
   [shared names:142–161](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/CallOpcodes.lean#L142-L161).
3. **Preserve the 74/120 builders.** Every site remains warm 1 with metadata
   exists 1 / size > 0 and actual property 0, so the warm-only resolver journal pairs
   remain cancelling. Do not select a special transfer/touch/delegation entry.
   See [raw builders:954–1112](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/benchmarks/real-transactions/tx0_entry_prefix.rs#L954-L1112).
   Existing entry chooses 0xf4 storage owner, caller, apparent value and static
   inheritance from its opcode and real parent context:
   [entry:94–126](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L94-L126).
   0xf4 is not the EIP-7702 property/packet on channel 31 path. Actual target I's code must be
   resolved from I's KV kind 16 metadata and catalogue, while storage remains P.
   The call-start `target_account` snapshot for DELEGATECALL describes storage
   context P and must not be mistaken for I's code identity.
4. **Generalize observation checks by scheme.** CALL/STATICCALL child CALLER
   equals parent storage ADDRESS; 0xf4 child CALLER equals actual parent cold field 0x33.
   CALL/STATICCALL storage becomes target; 0xf4 storage stays parent context.
   Child static is parent static OR opcode 0xfa. Apparent value is explicit CALL
   amount, zero for 0xfa, inherited actual cold field 0x34 for 0xf4. Preserve the current
   generic generated-context checker and code-hash→handle check; remove only
   the observer's root/0xf1/false-static assumptions. Compare calldata blobs
   against genuine parent RAM bytes; descriptors continue to borrow that RAM.
5. **Retain frame routing and true allocation.** For every actual entry, map the
   unique observed child host ID to the freshly emitted circuit owner and keep
   actual child lease on channel 25. Never derive owner from the host ID: intervening log snapshots
   consume the same allocator. At return, use the existing success/copy adapter
   and frame map to restore the parent, then continue the trace. Keep distinct
   saved height and memory checks: 0xf4 sites save H = 5 / M = 3; all four static sites
   save H = 17 / M = 13, whereas the first H = 3 / M = 3 fixture hid a potential swap.

No additional target code image is needed beyond the six already preloaded.
No cold-address append, memory-growing CALL, value transfer, empty-code touch,
native, depth/balance failure or reverted-child path is needed for these sites.
Those remain separate completeness domains; do not weaken existing guards to
pretend they were exercised. Source/frontend reuse still needs actual complete
generation/MessageClaim closure and proof gates after integration.
