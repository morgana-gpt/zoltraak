# Concrete tx0 completion map

This is a source-only implementation map for the original Shanghai transaction
`ad29c34823f2520465bb1e02280da53eb97d860aa101d741ff3ef29f7bcb1023`.
It does not add circuits or execute a new witness/proof. Protocol owns the
opcode/CALL scheduler; root owns the existing HashJob adapter; algebra owns
the first child arithmetic/pure-callee metadata gap. No owned files were edited.

Reviewed driver: [f703 entry/CALL frontier:1680–1714](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/benchmarks/real-transactions/tx0_entry_prefix.rs#L1680-L1714).
Reviewed root checkpoint `db0f828a667a35b41efced4101ef13b0955632c6` changes
the runner only; its actual code prelude is byte-identical to published
[83ec code loader:150–185](https://github.com/morgana-gpt/zoltraak/blob/83ec36585045f450cc1118759e311d902b2d5865/benchmarks/real-transactions/tx0_root_prelude.rs#L150-L185).
The later first-CALL generation gate is separate evidence, not evidence that
any of the continuation jobs below already ran.

## Actual workload and order

The complete retained trace has 4,821 opcode steps, 13 successful frames
(root plus 12 nested calls), 14 SHA3, 37 SLOAD, 16 SSTORE, 7 logs,
3 CALLDATACOPY, 1 CODECOPY and 5 RETURNDATACOPY visits. There are 5 CALL,
3 DELEGATECALL and 4 STATICCALL opcodes; all explicit nested values are zero.
There is no tx0 native, CREATE, SELFDESTRUCT, REVERT or failing child outcome.
Return-output copies are additional helper work, not included in the 9 copy
opcode visits. The 4 STATICCALL output buffers each copy 32 bytes; the other
8 parent output buffers request zero bytes.

These facts were read from existing data, without replay:

- `block-path/rsp-host-replay-v2/transaction-00.json`, SHA256
  `798e2f59f704d97289d2599e1a44f728c64d40d66bcdbdc6e338dfea163c3fdb`.
- `block-path/rsp-resource-capture-v1/resource-advice-00.json`, SHA256
  `b4a341df3a5621eaa54aeb575955f0d99e5ff59ad19601e62c626cd077e246c8`.
- Checked P0/Q0 input data `block-path/tx0-trie-inputs-v1/tx0-trie-inputs.json`,
  SHA256 `242eed96bd2f8c60c07e0f03aae5d6c21715bc44dec20575be5cb23c5350b412`:
  8 accounts, 20 slots, 6 nonempty code images and 267 trie-node preimages.

Paths above are relative to
`/home/codex/work/evm-message-proof-artifacts/`. Host frame IDs below are advice
identities; generated owners, code handles and clocks must remain source-derived.

| Priority / first sequence | Existing implementation | Concrete adapter work |
|---|---|---|
| 66–184, child frame 1 | Existing generic gather/Program::run; DIV first occurs at 78 | Resume the actual generated child context, not the root-only context assertion. Child CALLDATALOAD at 75 reads the inherited parent-RAM descriptor. Algebra checks DIV's Rust-tail callee metadata; do not treat a missing descriptor as pure. Later first MUL is 495 and EXP 825. |
| SHA3 185 | `opcode_KECCAK256_0x20_variant_1` (directory 313), `hash_slices::execute`, resume 317 | Exact request on channel 32 → completion on channel 34 plus private pending control on channel 35; first range is RAM offset 0, length 64, paid extent 96 bytes. Root owns this bounded helper. |
| SLOAD 186; SSTORE 240 | SLOAD 252 (all 37 actual reads warm), SSTORE 256/257; existing trie/current/original/warm histories | Gather from kind 11 current, kind 15 original and kind 13 warmth. The first required journal append is at SSTORE 240: declare the actual next triple through channels 24/23, then preserve the kind 11 write, signed refund cell and head on channel 21. |
| LOG3 298 | LOG family 286–289, shared copy engine | Read actual kind 17 log count and initialize RAM namespace 21 metadata through its root-issued scratch demand. Allocate a snapshot owner from actual allocator on channel 27, execute emitted copy request on channel 17, then `copy_resume` (ID 102). First data range is child RAM[96..128); 5 LOG3 and 2 LOG1 occur overall. |
| RETURN 338 | RETURN 259–262, `frame_call_return_success` 283, copy engine, resume (ID 102) | Halt packet on channel 16 consumes the actual child lease on channel 25 and saved parent cold cells. Preserve return descriptor/size and merged gas/refund; run real copy completion even when parent requested zero output. First child returns 32 bytes, parent resumes at sequence 339 with zero bytes copied. |
| CALL 388 and 863; DELEGATECALL 983; STATICCALL 1440 | Existing prepare/resolver/entry families | Reuse phase scheduling with a host-frame → generated-context map. DELEGATECALL preserves storage owner/caller/value while selecting target code. Four EXTCODESIZE visits start at 1,431 and need existing metadata/warm/journal bodies 269/270. No native worker is needed for tx0. |
| CALLDATACOPY 976, CODECOPY 1,251, RETURNDATACOPY 1,295 | Copy opcode families + `copy::execute` + resume (ID 102) | Derive source namespace/owner/offset/valid length from actual descriptors/catalogue, never from a blob handle. Child calldata can be namespace 0 parent RAM; code is namespace 5; returned bytes remain the terminated child's stable RAM view. |
| Root STOP at 4,820 | Root settlement + trie/RootPublic engines | Consume root lease and head, obtain settled packet on channel 88; finalize actual histories, P0→Q0 trie work and all 7 log/output claims; run complete MessageClaim validation before proving. |

Numbers are original maintained 897-directory names/IDs, not a prediction of
conformation counts. A ready candidate must still pass its actual local guards.

## Minimal shared phase adapter

The current prefix recipe dispatcher already supports Hash/TrieAccounts/RootAux,
but rejects Copy and RootPublic. The main loop also stops when there is no single
immediate successor control packet on channel 2. These are scheduler gaps, not missing opcode relations.
See [dispatcher:546–573](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/benchmarks/real-transactions/tx0_entry_prefix.rs#L546-L573)
and [frontier test:1704–1714](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/benchmarks/real-transactions/tx0_entry_prefix.rs#L1704-L1714).

For SHA3, LOG and copy, execute prepare → existing helper → actual resume as
one bounded phase. Append only actual produced frames. Require exact owned
request/pending/completion matching; aggregate their WordMessages and apply
current→final RAM/KV changes once. Internal tuples must cancel. This reuses the
existing ledger's multiset cancellation and keeps helper boundary rows private. A return phase additionally consumes
the actual child lease on channel 25 and restores a different generated context.

SHA3 ABI is exactly:

- Request: `[32,run,ticket,clock,namespace,owner,offset,length]`.
- Pending: `[35,run,ticket,frame,code,pc,gas,height,code_size,paid,dispatch,performed]`.
- Completion: `[34,run,ticket,end_clock,digest4,namespace,owner]`.
- Resume inputs: `pending[1..12] ++ completion[3..8]` (16 words).

The existing helper returns its request, completion and initial/final memory
rows; resume consumes both private packets and the genuinely reserved zero
stack word. See [SHA3 prepare/resume:109–164](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/KeccakOpcode.lean#L109-L164)
and [HashJob execution/report:222–331](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/hash_slices.rs#L222-L331).

Copy uses the actual emitted request on channel 17, not an independently chosen job:
`[17,run,token,clock,source_namespace,source_owner,source_address,target_owner,target_address,byte_count,valid_bytes,backward]`.
The helper follows real subjobs, returns completion on channel 6, and `copy_resume` joins
the saved continuation on channel 7. See [CopyJob:39–52](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/copy.rs#L39-L52),
[copy loop:408–445](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/copy.rs#L408-L445)
and [resume:269–276](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/CopySlices.lean#L269-L276).

Before either helper, materialize every required fresh RAM namespace 0 row through the
actual owned declaration demand. Their internal absent-RAM namespace 0 default is not a
provider. Compare every reported initial history against the ledger and merge
only actual returned histories. The present materializer deliberately handles
only frame RAM/stack/cold and immutable input; it must not be broadened to mint
journal or immutable code data. Journal uses `declare_journal_1..8`/anchor,
private cursor on channel 23 and root demand on channel 24. Log metadata uses existing scratch namespace 21 and its distinct root demand. See [materializer:613–692](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/benchmarks/real-transactions/tx0_entry_prefix.rs#L613-L692),
[journal:24–71](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/StorageJournal.lean#L24-L71)
and [root demands:89–97](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/RootAdmission.lean#L89-L97).

## Exact completion boundary

The shortest useful milestones are: first child through SHA3/storage; then its
first LOG and RETURN with restored parent; then all 12 joins and 9 copy opcodes;
finally root/public/trie closure. Do not wait for unsupported failure/native
domains before completing this all-success transaction.

At root STOP, the expected semantic result is status 0, unused execution gas
54,021, raw refund 5,600, empty root output and 7 ordered logs. Use the real
settled packet on channel 88 and generated kind 17/RAM namespace 21 snapshots to construct RootPublicJob;
its engine hashes actual output/log bytes before emitting public packets on channels 95/96.
See [public job:187–195](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/root_public.rs#L187-L195)
and [log hashing:457–492](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/root_public.rs#L457-L492).

Finalize each scratch, immutable/code, warm, journal, log-metadata and account/slot
provider against the actual last history. In particular, the prefix's deferred
Q0 endpoint timestamps must become actual matching final values/timestamps;
zero placeholders are not final authority. Feed the checked node preimages and
generated allocator into existing AccountTraversalJob, binding P0→Q0 and all
kinds 11/15/16/22 endpoints. Its allocated owners join the same stream as code,
children and log snapshots; only the actual final allocator is public.
See [account traversal inputs:85–96](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/trie_accounts.rs#L85-L96).

The resulting MessageClaim keeps only admission, P0/Q0, initial/final allocator
and expected semantic output/logs; `native_receipts` is empty for tx0. Run
`message_plan::execute`/`message_witness::validate` with no extra private rows.
Acceptance requires every actual local relation and the whole padded tuple
multiset to close, not merely the host trace checks or prefix ledger. Then use
the already passed original single-tiling message proof route. See
[claim boundary:13–52](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/message_witness.rs#L13-L52)
and [complete closure:138–176](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/src/programs/evm/message_witness.rs#L138-L176).

This reaches an admitted tx0 message proof only. Signed prelude, fee/refund-cap
settlement, ordered transaction/state threading and full block validity retain
their separate composed-verifier obligations.

## Checked LOG and first RETURN details

First LOG3 sequence 298 is within paid memory: offset 96, length 32, three topics,
gas 117,534→115,778 and height 15→10. Its actual kind 17 count row has owner
`[run,0,0]`, scope 0/key 0. Initial count 0 selects RAM namespace 21 cells 0..5, owner=run,
under the genuine root demand `[5,21,run,run,limit,final_clock]`.
The actual allocator `[27,N]` becomes `[27,N+1]`, emits snapshot demand
`[5,0,run,N,1,MAX64]`, request on channel 17 to copy child RAM[96..128) into snapshot N,
and saved continuation on channel 7. Metadata becomes three address limbs and a zero limb, `[N,32,3,0]`, three actual topics,
then a zero fourth topic. Count becomes 1 and the coupled undo stores previous 0.
Reuse generic gathering/declarations/copy; no separate LOG wrapper is needed.
See [LOG source:122–176](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/LogOpcodes.lean#L122-L176).

First RETURN at sequence 338 is within variant 2 (ID 260), offset 96/length 32, child gas 115,664,
paid extent 4. Let T be the actual emitted halt clock, not host sequence 338.
It emits `[16,run,child,T,0,115664,child,96,32]`. Success join 283 takes:

| Raw physical positions | Exact source |
|---|---|
| 0..7 | Halt packet on channel 16 payload run/child/T/status/gas/owner/offset/size. |
| 8..11 | Child cold 0x110: parent frame/code/code-size/PC. |
| 12..15 | Child cold 0x111: retained gas/H/M/cached dispatch. |
| 16..18 | Child cold 0x112: output offset/length/rollback mark; fourth limb literal 0. |
| 19..22 | Parent result/descriptor/size timestamps, common saved-cold timestamp. |
| 23..26 | Child refund, parent refund, their current timestamps. |
| 27 | Unused success journal-top advice (canonical 0). |
| 28..39 | Actual old parent result, return-descriptor and returndata-size words. |

This requires actual child lease on channel 25 and current RAM rows; absent parent refund cold 0x103
must be declared under its existing root demand, never supplied as host zero.
There is no refund field 0x105 in this source. The v6 generated child 276 saved
rows at stamp 1,963 are 0x110=`[1,2,16660,3245]`, 0x111=`[1976,3,3,80]`, 0x112=`[0,0,2,0]`.
Their source is external artifact `block-path/tx0-entry-v6-first-call/fragment/report.json`,
SHA256 `582b4fd6d080ef3597eac284c900f20ae54c445b9e5a4c50026dc9ad7a8d3823`.
Use live rows at return, not frozen entry timestamps. See
[raw40/resources:52–150](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L52-L150).

The join writes success at parent stack index H−1=2 while restoring **height H=3**.
It preserves returned descriptor `[child,96,32,0]`/size 32 despite output-copy length 0.
Parent gas is 1,976+115,664=117,640, paid extent 3, dispatch 80 and PC 3,245.
Success does not consume journal channel 21 or allocator channel 27. Real zero-copy request on channel 17
uses ticket T and clock T+1, completion on channel 6 has clock T+1, and copy_resume restores compact 9-word
hot at T+1. Thus host parent at sequence 339 has PC 3,244, gas 117,640, height 3 and 96-byte memory.
See [copy-done/resume:228–276](https://github.com/morgana-gpt/zoltraak/blob/f703c7c4210bb8f560a0836471e319304cdf6f32/ZoltraakEVM/ZkEvm/Circuit/CopySlices.lean#L228-L276).

The separate [return helper source](https://github.com/morgana-gpt/zoltraak/blob/b3781fd4bee4c948ba40b25073225381b5ada9a9/benchmarks/real-transactions/tx0_return_fragment.rs#L42-L173)
now provides exact preflight/raw40/join/copy assembly. It is a source-only,
uncompiled checkpoint; caller integration and functional/proof gates remain open.
