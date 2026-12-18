# Restricted Shanghai gas/refund review for block 18,884,864

The reviewed formulas contain no identified numerical mismatch on the listed
visited paths. This is a source review, not a proof that the restricted key
refines Shanghai. Compiled row/port correspondence establishes preservation of
the original relations; it does not establish the fork semantics of those
relations. No guard, circuit, witness generator or replay was changed here.

## Exact scope

The input is the original Shanghai block bundle with SHA256
`93884c0fdcdf9b0e113e88a51309ccd0fb531c193944b95e9b32d37cc32f70ad`.
The maintained original export has 897 sources, SHA256
`7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd`.
Ordinary Lean source below is pinned to published commit
`d34c9cb3c219105c0b75af88b21a86150d0bdbae`; the additive restricted profile
and native worker are pinned to
`11378b4ce4290b20908af79209df44d0c429bdb6`.

The retained host inventory has 172 CALL, 53 DELEGATECALL, 103 STATICCALL,
864 SLOAD and 321 SSTORE opcode visits. It has no CALLCODE, CREATE, CREATE2
or SELFDESTRUCT visits. These are opcode counts, not circuit component counts.
Across the 30 transactions, the largest transaction gas limit is 526,940,
observed memory size is at most 2,816 bytes and observed depth is at most 6.
Transactions 16 and 22 each call native address 1 with exactly 128 input bytes,
32 successful output bytes and 3,000 gas, returning zero gas.
See [opcode inventory:52–126](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/benchmarks/real-transactions/rsp-host-replay-v1/opcodes.csv#L52-L126),
[transaction inventory:1–31](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/benchmarks/real-transactions/rsp-host-replay-v1/transactions.csv#L1-L31)
and [native observations:37–64](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/benchmarks/real-transactions/rsp-host-replay-v1/summary.json#L37-L64).

The reference is the installed, locked Revm 19.7.0 stack: Revm and
precompile 16.2.0 point to `0f035fe685576410f851bf035d321a021477bc84`;
interpreter/primitives 15.2.0 point to
`bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa` in their Cargo VCS metadata.
Ten local reference files, including every reference file linked below, were
checked byte-for-byte against their published commit, not against a moving
branch. No build or replay/proof execution was run.

## CALL prices, forwarding and failure

The original resolver charges 100 warm / 2,600 cold, plus 9,000 for explicit
nonzero value, plus 25,000 only for CALL with value to an empty account.
Its empty-account test uses balance, nonce and code size. These agree with
the reference schedule provided those fields are genuinely bound to the
account/code histories. DELEGATECALL's inherited CALLVALUE does not become
an explicit transfer or stipend. STATICCALL has zero explicit value.
See [resolver:43–79](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L43-L79),
[entry:108–126](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L108-L126),
[reference prices:296–325](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/gas/calc.rs#L296-L325)
and [reference delegate/static entry:498–574](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/instructions/contract.rs#L498-L574).

After memory and access/value prices, let A be available gas. Entry forwards
F = min(requested, A − floor(A/64)), retains A − F and gives the child
F + 2,300 only for explicit nonzero value. Testing all upper 224 requested
gas bits before selecting low32 is exact because the cap is below 2³².
The reference charges the access price before this cap, then adds the stipend.
See [entry:109–119](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L109-L119),
[reference cap:46–66](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/instructions/contract/call_helpers.rs#L46-L66)
and [reference stipend:398–430](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/instructions/contract.rs#L398-L430).

The soft depth/balance failure returns A + stipend. This is not an extra-gas
bug: the reference returns the unused child allowance including its stipend
after the parent already paid the value price. Empty-code success has the
same accounting. Parent cold depth 1,024 is rejected; entered paths require
depth below 1,024. See [soft failure:47–65](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L47-L65),
[entered bounds:169–176](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L169-L176)
and [reference returned allowance/checkpoint:158–203](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/revm/src/context/evm_context.rs#L158-L203).

## Storage and rollback

The storage schedule matches the Shanghai reference: SLOAD costs 100 / 2,100;
SSTORE warm costs are 100 for unchanged/dirty, 20,000 for clean zero→nonzero
and 2,900 for other clean changes, with a 2,100 cold surcharge. The sentry
rejects gas ≤ 2,300. Clear refund is 4,800; resetting a dirty slot gives
19,900 or 2,800, with the corresponding signed clear cancellation.
See [pricing:24–48](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/StoragePricing.lean#L24-L48),
[SLOAD price:34–45](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/StorageOpcodes.lean#L34-L45),
[SSTORE sentry/static/refund:24–50](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/PersistentStore.lean#L24-L50),
[reference charge:172–230](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/gas/calc.rs#L172-L230)
and [reference refund:23–60](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/gas/calc.rs#L23-L60).

Original/current values are distinct histories; SSTORE carries the original
snapshot unchanged and journals current-slot and cold-warmth changes.
Rollback restores the previous KV payload and clears the consumed journal
triple. Kind 15 (original snapshot) is excluded from undo. The reference
similarly restores current slot values and warmth, leaving original values
unchanged. CALL-target warming precedes the child checkpoint in both designs,
so child failure must not undo the caller's target access.
See [SSTORE histories/undo:96–130](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/PersistentStore.lean#L96-L130),
[undo:27–68](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/Journal.lean#L27-L68),
[reference undo:329–403](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/revm/src/journaled_state.rs#L329-L403)
and [reference checkpoint placement:176–183](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/revm/src/context/evm_context.rs#L176-L183).

Success merges child unused gas and signed refund; REVERT returns unused gas
but discards the child refund; exceptional halt requires zero returned gas
and output. Signed overflow is checked on successful refund merges. These
match the reference outcome branches. See [return:61–95](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L61-L95)
and [reference return:264–305](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/interpreter.rs#L264-L305).

## Memory widths

The formula is C(w) = 3w + floor(w²/512). For new n ≥ old o, the helper
computes 3(n−o) + floor(((n−o)(n+o) + (o² mod 512))/512), exactly C(n)−C(o).
Its 21×22 product uses 43 bits; the complete 35-bit price is compared with
gas before subtraction. It is not narrowed to 32 bits first. Empty ranges
ignore arbitrary offsets in both implementations.
See [memory calculation/affordability:92–140](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/Memory.lean#L92-L140),
[full-range quote:168–189](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/Memory.lean#L168-L189),
[reference price:358–362](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/gas/calc.rs#L358-L362)
and [reference zero length:26–42](https://github.com/bluealloy/revm/blob/bd961b7ad0ca04cbc3005af25c7bd000f8bed6aa/crates/interpreter/src/instructions/contract/call_helpers.rs#L26-L42).

C(2²¹) = 3·2²¹ + 2³³ exceeds an admitted gas budget below 2³², so reachable
fresh frames cannot afford that extent. This argument requires genuine fresh
paid extent zero and linked helper/history transitions; it does not justify
arbitrary admitted paid-memory snapshots. Value stipends do not invalidate
the bound: their 9,000 price precedes a stipend of only 2,300. The 2,816-byte
host maximum is supporting observation, not the proof of this bound.

## Native 1, warmth and remaining obligations

The new worker subtracts 3,000 with a borrow guard and emits a normal successful
halt with the remaining gas. Its source enforces the actual aligned 128→32
domain. The reference charges the same amount but also supports padded/truncated
input and invalid-signature empty output. Those additional outcomes are absent
from this worker. Recovery remains a mandatory deterministic outer check;
the local circuit does not verify secp256k1. High-s recovery must be accepted
for this precompile even though transaction signatures reject high-s.
See [worker:13–59](https://github.com/morgana-gpt/zoltraak/blob/11378b4ce4290b20908af79209df44d0c429bdb6/ZoltraakEVM/ZkEvm/Circuit/EcrecoverPrecompile.lean#L13-L59),
[reference recovery:17–39](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/precompile/src/secp256k1.rs#L17-L39)
and [reference native outcomes:68–89](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/precompile/src/secp256k1.rs#L68-L89).

Three explicit composition obligations remain for the actual block:

1. Derive the exact initial warm account/slot sets from authenticated signed
   access lists and block context: sender, recipient, coinbase and native
   addresses 1–9 are initially warm. Public membership declarations alone
   authenticate consistency with supplied rows, not their Ethereum derivation.
   The current candidate generator constructs the right sets, but normalization
   explicitly leaves transaction prelude authority external. See
   [candidate sets:91–111](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/benchmarks/real-transactions/derive_message_boundaries.py#L91-L111),
   [public warm rows:75–93](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/RootTransientWarmth.lean#L75-L93),
   [normalizer contract:130–140](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/src/programs/evm/admitted_message.rs#L130-L140),
   [reference coinbase/access list:30–42](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/revm/src/handler/mainnet/pre_execution.rs#L30-L42)
   and [reference precompile warmth:100–107](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/revm/src/context/evm_context.rs#L100-L107).
2. Bind account emptiness, original/current storage, code size/properties and
   warm-history values through genuine trie/catalogue/provider jobs. Host
   snapshots, a `cold=false` observation or unrelated cancelling histories
   cannot supply this authority. Otherwise the correct price formula can be
   fed a false warm/empty/original value. This is the provider/coordinator seam,
   not a newly discovered constant mismatch.
3. Apply the final refund cap outside the message source to gross transaction
   gas **including intrinsic gas**: gross = gasLimit − unusedMessageGas,
   refund = min(rawRefund, floor(gross/5)), charged = gross − refund.
   Interpret signed root refund bits only after checking the valid final
   nonnegative domain; per-frame negative refunds remain legal. Bind that
   result to reimbursements and beneficiary fees. The source exposes raw
   refunds and explicitly excludes fees/caps. Candidate boundary derivation
   checks this arithmetic, but it is not a completed composed block proof.
   See [root boundary:16–43](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/ZoltraakEVM/ZkEvm/Circuit/RootSettlement.lean#L16-L43),
   [candidate cap/settlement:194–212](https://github.com/morgana-gpt/zoltraak/blob/d34c9cb3c219105c0b75af88b21a86150d0bdbae/benchmarks/real-transactions/derive_message_boundaries.py#L194-L212)
   and [reference refund/reimbursement:59–89](https://github.com/bluealloy/revm/blob/0f035fe685576410f851bf035d321a021477bc84/crates/revm/src/handler/mainnet/post_execution.rs#L59-L89).

General Shanghai completeness remains open. The fixed key rejects creation,
SELFDESTRUCT, delegation, post-Shanghai dispatch and ordinary low targets
10–17/256; it does not reinterpret those paths as Shanghai execution. Native
root calls and unsupported native outcomes are also outside this key/worker
domain. The guards are actual appended zero constraints, not a trusted fork
flag. See [profile guards:162–205](https://github.com/morgana-gpt/zoltraak/blob/11378b4ce4290b20908af79209df44d0c429bdb6/tools/evm-components/restricted_shanghai_overlay.py#L162-L205).
This audit does not establish all other opcode gas rules or complete message
closure, and does not replace the still-needed owned native receipt/return
composition or full block verifier.
