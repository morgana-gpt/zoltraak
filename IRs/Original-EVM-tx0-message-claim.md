# Typed actual tx0 message claim

`benchmarks/real-transactions/tx0_message_claim.rs` assembles only a candidate
typed public statement. It adds no witness rows and accepts no private endpoint
as a public assumption. This checkpoint is source-only and uncompiled; it does
not claim a closed MessageWitness, an accepted execution proof, or transaction
or block admission.

## Exact inputs and field map

The artifact root is `/home/codex/work/evm-message-proof-artifacts/`.
The existing gate must hash-pin the complete files before calling the helper:

| File relative to the artifact root | SHA256 |
|---|---|
| `real-transactions/pinned-v1/extracted/rsp-mainnet-18884864.json` | `93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad` |
| `block-path/message-boundaries-v1/message-boundaries.json` | `28082fd423aaf294276205121f6978097465659f9df46a44a67064bdf6ee4c1d` |
| `block-path/rsp-host-refunds-v1/transaction-00.json` | `d87ef10b0c42e1f9d2767936fd205786b6c41b55885fcf8c28c3080a65532cc0` |

Let `phase = boundaries.transactions[0]`, `candidate = phase.candidate_message`.
Transaction hash is `0xad29c34823f2520465bb1e02280da53eb97d860aa101d741ff3ef29f7bcb1023`.
The raw host fields are reference expectations; actual resource closure and the
fixed compiled source must prove that execution emitted those public values.

| MessageClaim field | Exact source / rule |
|---|---|
| `admission` | Actual original prelude admission; compare typed serialization against `candidate.admission`. Keep the full environment, 59 input bytes and admitted warm sets. Run/generation are 1,208,631,296, initial clock 10, execution budget 126,817. |
| `old_root` | `candidate.old_root`, checked against `phase.prepared_root` = P0 = `0xe0ca52bd16db97b3f9e49602540dd0f922dd09215b4404d42de25313f3a3ffe4`. |
| `new_root` | `candidate.new_root`, checked against `phase.message_root` = Q0 = `0xa0dd5092261f0c623de4451b19434df239009839b33a5a3effb76491068ea8b9`. |
| `initial_next_owner` | 1, the actual root-prelude incoming `[27,1]`, not the immutable input owner 2⁴⁸. |
| `final_next_owner` | The actual surviving global `[27,next_owner]` after every message, snapshot, hash and trie job. No constant or prelude frontier is substituted. |
| `expected` | Parse `candidate.expected` unchanged via `public_claims(boundaries)`. Do not reconstruct it from RootPublic's witness report. |
| `native_receipts` | Empty for this actual tx0. Any native public receipt emitted by an accidental trace remains an unclosed mismatch. |

The roots are the post-prepayment / post-message cut P0→Q0, not the parent S0
or post-fee S1. The prelude uses this same admitted context and initial owner:
[prelude checks:202–244](https://github.com/morgana-gpt/zoltraak/blob/82f7a538e2ddb973ef777078428b560968ad5f56/benchmarks/real-transactions/tx0_root_prelude.rs#L202-L244).

The expected summary is status 0, unused gas 54,021, raw refund 5,600, empty
output, Keccak(empty), and 7 logs. In the raw host file, the unique root
`trace.calls` event with `event == "call_end"` and `host_frame_id == 0` supplies
`gas_remaining == 54021` and `refund_counter_before_cap == 5600`. Keep these
separate from top-level charged gas 139,116, gross gas 144,716, and
`unused_limit_minus_charged_gas == 59621`. Here the capped refund happens to
equal the raw counter; that coincidence is not the interface rule. Existing
[expectation derivation:77–88](https://github.com/morgana-gpt/zoltraak/blob/82f7a538e2ddb973ef777078428b560968ad5f56/benchmarks/real-transactions/derive_message_boundaries.py#L77-L88)
preserves the raw counter and hashes raw output/log data bytes.

## All seven ordered events

Address aliases: R = `0x00000000009e50a7ddb7a7b0e2ee6604fd120e49`,
W = `0xc02aaa39b223fe8d0a0e5c4f27ead9083c756cc2`,
T = `0xd46ba6d942050d489dbd938a2c909a5d5039a161`,
A = `0xcb2286d9471cc185281c4f763d34a962ed212962`,
B = `0xc5be99a02c6857f9eac67bbce58df5572498f40c`.
These are address/code identities, not allocated circuit handles.

Topic zero values are:

- Transfer = `0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef`.
- Sync = `0x1c411e9a96e071241c2f21f7726b17ae89e3cab4c78be50e062b03a9fffbbad1`.
- Swap = `0xd78ad95fa46c994b6551d0da85fc275fe613ce37657fb8d5e3d130840159d822`.

Each row maps host `logs[i]` to `candidate.expected.events[i]` without sorting.
Address topics are left-padded to 32 bytes; inactive topic slots are zero.
Every 256-bit hash/topic uses four little-endian u64 limbs; address uses three
limbs with the high limb at most 32 bits. The hash column is the network-byte
hex presentation of the same four-limb `data_hash`.

| i | Emitter | Active topics in order | Data bytes | Data Keccak256 |
|---:|---|---|---:|---|
| 0 | W | Transfer, R, A | 32 | `fe9d5d2cf3b06b6a0089476c801c7d2e5dc20ad998ddb74b47acff13e5b01a4f` |
| 1 | T | Transfer, A, B | 32 | `1a7a1f607704f2bb8a42343d5accb53d3b306c47ee575d7f1ec403e52208eb4a` |
| 2 | A | Sync | 64 | `c61b1f4f144ad70a90d206286bf9dbf06ca76ff636e03fb4c9a9c8054a41c26e` |
| 3 | A | Swap, R, B | 128 | `003206c1777718e2c9b2e756eb70c1de8c2665f78524a28b5726d0822ed553df` |
| 4 | W | Transfer, B, R | 32 | `47a8ff07275a894eef66d00e6116793e9abab820a872986f119567e40a2f3013` |
| 5 | B | Sync | 64 | `077d9a84cf2ba732f16986db5774fd113db63c6302c27cf997a8f25b96b992b9` |
| 6 | B | Swap, R, R | 128 | `008f86eb56ee73d544a280cc894a55ef40a1d0b59487012aae6d347fc5118503` |

RootPublic must obtain the matching count/metadata/snapshots from genuine
generated histories. Its real hash jobs bind those bytes to the independent
expected values; the CPU claim assembler does not add RAM authority. See
[expected input API:140–195](https://github.com/morgana-gpt/zoltraak/blob/82f7a538e2ddb973ef777078428b560968ad5f56/src/programs/evm/root_public.rs#L140-L195)
and [actual output/log loop:389–519](https://github.com/morgana-gpt/zoltraak/blob/82f7a538e2ddb973ef777078428b560968ad5f56/src/programs/evm/root_public.rs#L389-L519).

## Closure requirement

The helper's `initial_boundary()` / `final_boundary()` calls check public schema
only. Literal initial rows are normalized 89/90/101, roots 100 and allocator 27;
literal final rows are summary 95, seven ordered 96 rows and allocator 27.
Private halt 16, lease 72, settled result 88, RAM/KV histories and internal jobs
must all close through actual producers/consumers. They never enter the claim.
See [typed boundary API:15–52](https://github.com/morgana-gpt/zoltraak/blob/40975fb1eab0be883f924073c25b926482462bd1/src/programs/evm/message_witness.rs#L15-L52).

After assembling, the caller must validate the complete `MessageWitness` against
the same source table and use the actual typed proof bridge. Only that complete
gate can establish that the dynamic allocator, all public values and the P0→Q0
state transition are bound. Enclosing signature/prepayment/fees/receipt/block
composition remains separate.
