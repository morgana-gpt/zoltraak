# Minimal deterministic outer verifier for the actual message batch

This records the original implementation contract. Its bounded historical
domain now has an implemented, passing
[all-30 accounting gate](../benchmarks/real-transactions/outer-all30-v1/README.md).
The [current overview](Full-block-next-steps.md) states completed coverage and
remaining general-fork obligations. The contract refines the existing
[composition specification](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/IRs/Original-EVM-block-composition.md#L81-L143)
against the interfaces present when the contract was written; the subsequent
runtime results are recorded separately rather than inferred from this plan.

The immediate data set is historical mainnet Shanghai block 18,884,864: 30
transactions and 16 withdrawals. The original RCS development target remains
Osaka. This plan does not change either fixture or fork. A fixed source profile
valid for this historical execution is an acceptance prerequisite, not a flag
the prover can set. The original two-message experiment proved cuts 0 and 2
and omitted transaction 1. The current ordered 30-message aggregate and
forward-accounting gate supersede that experiment's coverage boundary.
[Explicit pair scope and actual proof verification](https://github.com/morgana-gpt/zoltraak/blob/e2ce09ec6a26f5b85aef2115ece31e4301e2b82a/benchmarks/real-transactions/message_pair_proof.rs#L227-L272).

## Acceptance inputs and fixed authority

The verifier fixes a chain configuration, authenticated parent hash, target
header hash, source/profile digest, compiler/key identity and resource limits.
Parent consensus authentication is external to execution-payload validation.
The target header may be the execution payload being validated; its claimed
state and receipt roots are checked, not assumed correct. The source includes
the reviewed native worker, any required overlap guards and the empty-code
property correction. A manifest label or compiler coordinate certificate alone
does not establish EVM semantic refinement.

Untrusted evidence contains:

```text
exact parent/target headers, ordered raw signed envelopes and withdrawals;
30 typed MessageClaims in transaction order, counts_by_message;
one aggregate proof Header and raw proof bytes;
hash-addressed MPT node preimages sufficient for preparation and fee actors;
ordered log-data byte preimages and optional root output byte preimages;
authenticated ancestor headers required by the admitted BLOCKHASH environment.
```

The existing bundle can supply the header/body fields, but canonical encodings
and hashes must be recomputed. A `from`, phase root, fact Boolean, delta,
reference receipt, host status, `pending_native_checks=0`, `accepted=true`, or
serialized `statement.json` never supplies authority. Missing trie nodes are
errors; zero requires a proved absence or authenticated empty root. The
[existing lookup](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/audit_block_input.py#L83-L127)
already has that distinction.

The serial provider outputs are useful node/preimage candidates. Their
`before_transaction/prepared_message/message_result/settled_transaction`
roots and admission candidates are assertions to rederive, not additional
commitments. In particular, their prefix reconstruction still uses host state
deltas. [Current extractor provenance and limitations](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/message_trie_inputs.py#L207-L225).
Neither the extractor nor the host replay is called by the acceptance path.
Their node union must also cover every accounting lookup at S_i and Q_i; P/Q
account labels alone are not such a proof. Missing branches require additional
raw hash-checked path preimages, not a fallback to cached account fields.

## Existing functions versus required glue

| Obligation | Reuse | Exact missing connection |
| --- | --- | --- |
| Header, body and parent authentication | `audit_block_input.header_hash`, `indexed_root`, `NodeDatabase`; its pinned main checks header hashes/link, parent-derived base fee, transaction and withdrawal roots. | Call the algorithms in-process on verifier-selected inputs; complete the chosen header/profile checks. A prior audit JSON is insufficient. |
| Signed sender and transaction fields | `decode_transactions` uses Alloy canonical EIP-2718 decode/re-encode, protected chain ID, explicit low-s rejection and recovery. | Extract a signature/decoder-only entry point with no Revm call; return typed decoded fields and recovered sender rather than trusting body JSON. |
| Preparation and fees | `account_at`, `adjust_accounts`, `intrinsic_gas`, `add_delta`; `UpdatableTrie` and `apply_account_changes`. | Compute preparation from current authenticated root; compute fees forward from the proof's Q root and result. Do not run the current phase-generator main. |
| Aggregate message proof | `MessageProofBridge::new`, `statement_many`, `Verifier::from_rcs`, `Verifier::verify`; the original-key verifier-only gate now passes. | Extend the reviewed verifier policy to the corrected guarded/native key, then require every ordered claim in the outer consumer. No witness frames or `prepare_many` are required. |
| Native recovery | `check_native_receipts::check_public` and `check_recovery`, plus typed claim shape checks. | Feed exactly the verified claims' receipt rows to the existing public-row checker, with runs/count derived from those claims. No separate unbound receipt file is accepted. |
| Receipts and bloom | Alloy `Receipt`, `ReceiptEnvelope`, `with_bloom`, `calculate_receipt_root`, bloom OR, already used in replay. | Construct these from verified summary/events and matching raw log preimages, replacing every `execution.result` dependency. |
| Withdrawals and final root | `apply_withdrawals` and `indexed_root`. | Invoke after the last forward fee root, not after applying host deltas; compare the computed root to the target header. |

Source locations for these reuse claims:
[header/body audit](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/audit_block_input.py#L228-L253),
[signature-only reusable portion](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/tools/rsp-offline-replay/src/main.rs#L342-L368),
[checked account arithmetic and intrinsic gas](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/derive_message_boundaries.py#L30-L74),
[MPT updates](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/reconstruct_state_root.py#L108-L146),
[actual receipt/root construction](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/tools/rsp-offline-replay/src/main.rs#L419-L447),
[withdrawal update primitive](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/reconstruct_prefix_roots.py#L14-L33).

These primitives have bounded fixture domains. `adjust_accounts` requires
existing, nonempty accounting actors; `apply_withdrawals` currently requires
positive amounts. Preserve these rejections unless a reviewed general case is
implemented. `number(None)` and `hex_bytes(None)` in the encoding utility are
convenience defaults, not strict outer-input parsing: the new entry point must
require every mandatory field before invoking them.
[Defaults](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/eth_encoding.py#L11-L25).

## Exact state, gas and claim procedure

Let S_i be the settled state before transaction i, P_i its post-prepayment
state, and Q_i the message proof's post-cleanup state. Start S_0 at the
authenticated parent state root. For this Shanghai block there are no later
fork beacon-root/history/request-queue system transitions to insert. Do not
reuse that statement for Osaka: an Osaka payload needs its actual pre/post
system transitions and admission rules.

For every i in exactly 0 through 29:

1. Decode the original raw envelope, verify its signature and recover sender.
   Accept only the pinned protected types 0/1/2 and chain ID 1; parse every
   integer with its Ethereum width and reject unsupported CREATE or other
   domains in this initial controller. Access-list charges count occurrences,
   including duplicates; the initial warm set is deduplicated. Read the sender
   at S_i by MPT, require matching nonce, permitted empty sender code and
   sufficient balance. Check nonce increment, intrinsic gas and remaining
   block gas-pool admission `gasLimit <= blockGasLimit - cumulativeCharged`.
   Do not replace the fee cap with the effective price for affordability.

2. For type 2 set p = baseFee + min(priorityCap, feeCap - baseFee), with
   priorityCap <= feeCap and feeCap >= baseFee. For types 0/1 require gasPrice
   >= baseFee and use p = gasPrice. Check sender balance >= G*feeCap + value
   as a full ordinary integer; debit G*p and increment nonce by actual MPT
   writes to derive P_i. Coalesce aliased account deltas before updating.
   No host execution delta is applied. Require claim.old_root == P_i.

3. Derive and compare the complete typed admission: recovered caller, exact
   CALL target/value/calldata, execution gas G - intrinsic, effective GASPRICE,
   chain/block environment, access-list slots and initial warm accounts. For
   this profile the native initial warm set is addresses 1 through 9 plus
   sender/target/beneficiary and access-list addresses. Validate the admitted
   BLOCKHASH list against authenticated ancestors, or enforce a separately
   reviewed proof-bound domain excluding unsupported history requests. Root
   and environment fields are not copied from `candidate_message`.

4. Collect the typed MessageClaim with its proposed Q_i and public result.
   Decode `refund_bits` as signed 64-bit, not as an unsigned credit. The
   smallest actual-block controller can require proof-bound status=success
   and nonnegative refund for all 30 messages, failing closed outside that
   observed domain. A future failure path must use the actual rollback root
   and status rules; it must not substitute S_i or infer failure from replay.
   Enforce 0 <= L <= G - intrinsic for the claim's unused execution gas L.

5. Put u = G - L, rho = min(rawRefund, floor(u/5)), charged = u - rho. Return
   (L + rho)*p to sender; credit charged*(p - baseFee) to beneficiary. These
   are full checked integer operations. Authenticate accounting actors at
   claim.new_root = Q_i, apply only these computed credits forward, and obtain
   S_(i+1). Sender and beneficiary may alias: sum credits before the one
   update. Base-fee burn is the uncredited remainder, not another account
   write. Check all amount/balance widths and exact accounting identities.

6. Append this charged gas to cumulative gas; reconstruct the receipt from
   this proof-bound result as described below. The next transaction reads
   S_(i+1), never its extractor's advertised prefix or P/Q snapshot.

The arithmetic can run before the aggregate proof decision on proposed
claims, provided nothing is accepted or committed until that proof and every
other check succeed. This removes any apparent cycle between reconstructing
the public statement and learning Q_i. The proof binds the proposed values;
the outer equations link them to the signed ordered block.

The current phase generator does the opposite for Q: it applies the host delta
and reverses fees from that settled root. That is useful witness generation,
not this verification procedure.
[Exact current dependency](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/benchmarks/real-transactions/derive_message_boundaries.py#L194-L215).

## The actual aggregate proof decision

Add a small Rust verifier entry point using the existing RCS library. Its
input is the bounded typed claims/count table, aggregate Header and proof
bytes, plus a verifier-owned source/key configuration. The source file/hash
and expected `program_id()` are fixed independently of the evidence. Build
the same MessageProofBridge from that source; rebuild
`bridge.statement_many(&claims, &counts_by_message)`; invoke the final
`key.verify(&statement, &header, &proof)` and require true. Reject trailing,
truncated or malformed proof input through that actual decision. Never accept
the report of a prior run or a statement loaded verbatim from an evidence file.

The public statement constructor fixes one entry and derives transport counts
and public read-once rows from typed claims. Original visit counts are bounded
proof metadata, not a replacement for execution constraints. The outer layer
must require exactly 30 claims and their exact transaction-index association;
core batching does not enforce a block's transaction order or state chain.
`boundaries_many` already requires fresh run/generation/input-owner labels,
continuous increasing allocator endpoints and exposes only the first/last
allocator endpoints. Use those checks; do not expose intermediate private
RAM/KV/job/control endpoints.
[Statement reconstruction](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/src/programs/evm/message_proof.rs#L338-L389),
[batch boundary construction](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/src/programs/evm/message_batch.rs#L20-L73).

Use the final `Verifier::verify`, not success of `verify_core` or extraction of
child obligations: the latter still returns an undecided tensor equality.
[Actual final decision](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/src/verifier/mod.rs#L182-L207).
`prepare_many` remains producer-side witness validation, not a substitute for
this verifier-only entry point. No new proof protocol is needed.

The concrete new verifier API can be limited to
`verify_message_batch(fixed_config, claims, counts_by_message, header, proof)`.
It returns only the exact decoded claims/receipt rows after final verification,
or an error. Its caller already holds the raw claim bytes and checks their
typed equality with the admissions/roots derived above; a subprocess form must
bind its result to those exact input bytes and the fixed configuration. It
never consumes a supplied `verification_result` field or producer report.

## Native and receipt completion

Flatten native receipts from those same typed claims, preserving their runs.
Check every row with the existing public NativeReceiptV1 crypto checker;
derive expected runs/count from the claims rather than from a host-native
inventory. The fixed source/bridge must retain its emitter/no-private-consumer
tag audit so omitting a live native output cannot privately close its bus row.
The existing claim check enforces run, owner interval, clocks and uniqueness,
but explicitly does not authenticate recovery.
[Claim checks](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/src/programs/evm/message_witness.rs#L29-L71),
[source tag audit](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/src/programs/evm/message_proof.rs#L131-L166),
[actual crypto call for every public row](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/tools/rsp-offline-replay/src/bin/check_native_receipts.rs#L148-L194).

The bounded checker covers address-1 success, exact 128 input/32 output bytes
and gas debit 3,000. Transaction signatures require low-s; ECRECOVER accepts
high-s using its own recovery/parity rule. Neither host-input checker mode nor
receipt shape alone closes this obligation.
[Recovery distinction](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/tools/rsp-offline-replay/src/bin/check_native_receipts.rs#L119-L145).

For each public event, require its exact consecutive index, address/topic
widths, topic count and zero unused topic limbs. Decode little-endian limbs
to the original fixed-width big-endian Ethereum address/topic/hash bytes.
Require supplied data bytes have the public length and Keccak hash. Build
ordered Alloy logs from these bytes and the public address/topics. No log is
added, omitted or reordered; there is no separate trusted log address list.
The existing PublicClaims checks establish the structural padding/index
conditions, not raw byte availability.
[Public types/checks](https://github.com/morgana-gpt/zoltraak/blob/28680e3d873248259af5afe355ee7ed680462a89/src/programs/evm/root_public.rs#L113-L191).

Construct the receipt's status from the proof status (success=1, revert/fault=0),
cumulative gas from the forward settlement, and type prefix from the original
signed envelope. Compute each bloom and indexed receipt trie; OR blooms and
compare root, block bloom and final cumulative gas with the target header.
If raw root return bytes are supplied, check their public length/hash too;
they are not a receipt field. The receipt commitment does not require return
byte availability if the composed statement promises only the proof-bound
return hash/length.

Finally verify the exact withdrawal list and its indexed MPT commitment,
apply amount*10^9 balance credits at S_30, and require the resulting state root
equal the target header. No target sampled-account map substitutes for the
full persistent trie-root update.

## Smallest implementation sequence and remaining obligations

1. **Verifier-only aggregate binding:** typed evidence decoder, fixed source
   and key, `statement_many` reconstruction and final `Verifier::verify`;
   reject a claimed verification Boolean. Existing pair artifacts can be used
   as a two-cut regression, explicitly not the 30-transaction acceptance case.
2. **Forward state composition:** expose existing strict MPT/arithmetic
   functions to the controller; derive admissions from the signature-only
   decoder; replace all host-delta/reverse-fee paths with the forward procedure.
   Keep serial extractor outputs only as node/preimage candidates.
3. **Public-byte completion:** reuse existing native public-row checker,
   receipt/bloom code and withdrawal updater; connect all of them to the same
   claims and target header; emit acceptance only after their conjunction.

This is the shortest non-succinct outer path: deterministic host cryptography
and authenticated updates around one execution IOP. There is no new crypto
protocol, generic interpreter, admission oracle or privately trusted endpoint.
No controller is added in this leaf: a shell wrapper around current reports
would not perform the missing fixed-key/statement decision and forward state
linking, so it could not honestly report block acceptance.

The original-key [verifier-only executable now passes](../benchmarks/real-transactions/message-pair-verifier-only-v1/README.md)
actual final verification and altered-claim rejection. It accepts only its
fixed 897-source policy; accepting the guarded/native key requires a separately
reviewed exact source/worker/key policy. This does not implement the rest of
the outer consumer.

Named unresolved obligations are: the selected historical source's semantic
overlap/refinement and gas/native scope; complete genuine witnesses for all 30
messages and native rows under one fixed key; the guarded-key verifier policy;
forward preparation/fee/receipt glue; exact historical header/fork checks and
authenticated ancestor availability; bounds/decoder review; and consensus
authentication of the parent/payload. Published host root checks, provider
extractions and the accepted 0+2 pair do not discharge these by themselves.
No Osaka full-block validation, formal refinement theorem or block occupancy
result is claimed here.
