# Concrete block composition over the original message proof

This is a source-audited design, not a new verifier, proof or full-block result.
The proposed fastest prototype is a **non-succinct composite execution-block
verifier**: deterministic parsing, cryptography and authenticated state updates
surround the existing message-execution proofs. No post-prelude state, sender,
fee result, native return or receipt is accepted merely because a prover labels
it authoritative. These outer checks are not claimed to run inside the IOP or
to preserve zero knowledge.

## What the original statement already binds

`AdmittedMessage` contains caller, target, value, execution gas, literal input,
environment and warm sets. It has no signed envelope or signature. Its
normalizer constructs public packets; it does not validate a transaction.
[Actual input type](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/admitted_message.rs#L60-L84).

`MessageClaim` adds old/new account roots, allocator endpoints and a result/log
claim. The old root is **after irreversible transaction preparation**, before
message value/touch/create effects. The proof bridge reconstructs the public
89/90/101/100/95/96 packets from this claim; it does not certify the admission
that generated it. [Claim/boundaries](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_witness.rs#L12-L46),
[actual statement construction](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L259-L288).

Reusable work includes finite opcode/helper matrices; owned control, memory,
call/copy/hash and rollback protocols; actual Keccak-f and integer-product
relations; code-hash manifests; canonical paired account/storage trie work;
and actual output/log hashing. Public events contain ordered addresses/topics,
data length and data hash, rather than receipt RLP or a bloom.
[Result/event types](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/root_public.rs#L113-L181).

Root settlement exposes unused gas and raw message refund; it does not apply
transaction refund caps or fee transfers. Batch normalization checks fresh
run/generation/input-owner labels, not state-root or receipt continuity.
[Settlement](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/RootSettlement.lean#L14-L53),
[batch normalizer](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/admitted_message.rs#L293-L307).

## Typed public claim and untrusted evidence

The minimal public statement fixes hashes and a configuration, not a list of
trusted execution admissions:

```text
BlockClaim {
  chain_config_digest, fork_profile,
  parent_header_hash, target_header_hash,
  fixed_message_program_and_verifier_key_digest
}

BlockEvidence {
  parent_header_bytes, target_header_bytes, exact_body_bytes,
  ancestor_headers_needed_for_BLOCKHASH,
  ordered_transaction_links,
  authenticated_preparation_and_fee_update_nodes,
  withdrawal_and_other_system_transition_evidence
}

TransactionLink {
  transaction_index,
  message_claim, message_proof, proof_metadata,
  preparation_update_evidence, fee_update_evidence,
  ordered_log_data_preimages
}
```

All evidence is untrusted. The verifier hashes/parses the headers and body,
derives the active fork from the fixed chain schedule, checks the requested
parent relation, and recomputes the transaction/body commitments. The index
set must be exactly 0 through transaction_count−1 in order: no omitted,
duplicated, reordered or privately added transaction is permitted.
The program/key must be fixed independently of the prover. Consensus validity
of the parent and beacon block remains a separate stated trust boundary; this
is execution-payload validation relative to that authenticated parent.

For Shanghai, header/body checks include number/timestamp/gas-limit/base-fee
rules, gasUsed, transaction root, receipt root, block bloom, ommers conditions
and withdrawals root. Chain ID comes from configuration, not from a caller's
unverified environment. The authenticated ancestor chain supplies BLOCKHASH;
missing legitimate history may not silently become an admitted zero.

## Ordered state and accounting invariant

Let Sᵢ be the active world root before transaction i. Let Pᵢ be its verified
post-preparation root and Qᵢ its post-message/rollback/cleanup root. The only
permitted chain is:

`Sᵢ → verified preparation → Pᵢ → message proof → Qᵢ → verified fees → Sᵢ₊₁`.

1. Decode the exact signed envelope canonically, verify its signing hash and
   ECDSA/recovery constraints, and derive the sender. Apply the selected fork's
   transaction type, chain ID, signature, nonce, sender-code, gas, initcode and
   fee-cap rules. Unsupported types fail closed. A host-provided sender is not
   an authorization proof.
2. Read nonce/balance/code from MPT paths authenticated at Sᵢ. Check exact nonce,
   affordability and all arithmetic widths; increment the nonce and debit
   the real upfront amount. Apply any fork-required authorizations, preserving
   their irreversible refund baseline separately. Compute Pᵢ by actual trie
   updates. Duplicate/aliasing account writes must be coalesced or sequenced
   against the latest root, never applied independently to stale paths.
3. Derive the entire message admission from that transaction and preparation:
   caller, CALL/CREATE kind, target, value, exact calldata/initcode bytes,
   post-intrinsic execution budget, effective GASPRICE, block environment,
   access warmth and code/authorization effects. Access-list gas counts retain
   duplicates while the actual warm set is deduplicated. Compare this derived
   admission exactly to the message claim, including old_root = Pᵢ.
4. Verify the existing message proof under the fixed fork-correct key. Its
   claimed Qᵢ and result are then bound by the actual execution constraints and
   private resource closure. Failed execution does not undo the sender nonce,
   prepayment or authorization effects preceding Pᵢ. Use the actual cleanup
   root, not a blanket replacement by the block's original root.
5. Apply refund limits/floors and fee transfers using the proof-bound unused
   gas and raw refund, plus the separate preparation baseline. Verify all state
   reads/updates at Qᵢ and compute Sᵢ₊₁. No `fees_done` or `prepaid` flag can
   substitute for these calculations. Only after this transition may the next
   transaction read its nonce/balance/original-storage snapshot.

Decode the raw refund as signed 64-bit data. Combine the irreversible
authorization baseline with the successful message delta; a failed message
contributes zero delta, not a cancellation of the preparation baseline. Enforce
the fork's final-counter requirements before applying the refund cap. This
distinction is absent from the old message's raw-refund output alone.

For an ordinary Shanghai type-2 transaction, set p = baseFee +
min(priorityCap, feeCap−baseFee). Affordability uses gasLimit·feeCap + value;
the actual upfront gas debit uses gasLimit·p. If I is intrinsic gas and L the
proof-bound remaining execution gas, u = gasLimit−L already includes I.
For Shanghai the irreversible refund baseline is zero. Require the final
combined counter r ≥ 0 and set ρ = min(r, floor(u/5)); ρ is gas, not ether.
Charged gas is u−ρ; return (L+ρ)·p to the sender and credit
(u−ρ)·(p−baseFee) to the beneficiary. Products are ordinary checked integers,
never F64 scaling.
[EIP-1559](https://eips.ethereum.org/EIPS/eip-1559),
[EIP-3529](https://eips.ethereum.org/EIPS/eip-3529).
Later calldata floors require their own post-refund settlement rule; an
intrinsic-gas check alone is insufficient.
[EIP-7623](https://eips.ethereum.org/EIPS/eip-7623).

Fresh local run/generation labels are not transaction hashes or persistent
account epochs. Separate legacy message proofs may use separate runs and
reauthenticate state from each Pᵢ; this avoids silently rewriting readonly
environment histories in one shared run. The outer composition owns one
global allocator stream or explicitly disjoint ranges, including immutable
input/provider reservations. Run changes may not reset resource freshness.

## Receipts, withdrawals and fork-sensitive execution

The verifier checks each supplied log-data byte string against the message's
bound length/hash. It builds the canonical receipt with the transaction's
type/status, cumulative charged gas, bloom and exact ordered logs; hashes the
indexed receipt trie; ORs receipt blooms; and checks the header totals. A log
data hash alone is not a receipt encoding. Status maps success versus failed
message results according to the fork. Root return bytes need not become a
receipt field merely because the message proof also binds their hash.

After Shanghai user transactions, validate all withdrawals and their indexed
MPT commitment, apply each balance credit amount·10⁹ wei with no gas charge,
and compare the resulting state root to the header. This execution-layer
withdrawals root is not the beacon SSZ root. Consensus eligibility/scheduling
is a separate condition on the authenticated consensus payload.
[EIP-4895](https://eips.ethereum.org/EIPS/eip-4895).
Other forks require the exact pre/post system calls, blob accounting and
execution-request commitments in their specified order; they cannot be
omitted behind a generic `system_done` boundary.

The original account terminal enforces destroyed ⇒ created. That is a real
fork-sensitive deletion rule, so a Shanghai block cannot simply be run under
the later key by changing a header flag.
[Actual predicate](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/TrieAccountValue.lean#L69-L92).
Opcode availability, delegation, gas and native-address dispatch must also
match the selected fork. Any restricted compatibility claim needs executable
guards; a reference-client output match alone is not such a guard.

The 897 profile's native implementations cover identity, SHA-256, RIPEMD-160
and BLAKE2F. [Declared native scope](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/IRs/Concrete-design.md#L176-L180).
Distinguished Keccak/integer multiplication do not supply sender
ECDSA or every EVM precompile. An unsupported invoked precompile blocks that
transaction. Moving a real accelerator to the outer verifier would require
an explicit input/output/gas/byte receipt bound to the message proof and a
deterministic checker, not arbitrary private boundary packets. No such bridge
is asserted here.

## Sound-composition target and first concrete gate

Conditional on the fixed message circuit implementing the selected fork's
message semantics, its RCS/PCS soundness and the cryptographic assumptions,
acceptance of every deterministic outer check plus every bound message proof
implies the complete ordered execution transition from the parent state root
to the target header's root, with matching receipts, gas and bloom. This is a
composition target, not a completed Lean theorem or an assertion that exporter,
compiler and EVM refinement have already been proved.

The pinned RSP block 18,884,864 is an actionable input candidate: 30 signed
envelopes, parent/target headers, 16 withdrawals and account/storage proof
nodes are retained. Its extraction explicitly marks sender recovery and
state-trie proof verification as false, and has no receipts/traces/per-tx
prestate. First authenticate that data and establish a fork-correct key; then
produce the genuine transaction-by-transaction trace/message witnesses and
all intermediate root/fee/log evidence. Reject changes to sender/envelope,
nonce/debit/refund/beneficiary, transaction order, log bytes/receipt, withdrawals,
and any intermediate or final root. Do not use the Scroll 52-execution-gas
example's Osaka-invalid signed envelope as a valid transaction target.
The [engineering inventory](https://github.com/morgana-gpt/zoltraak/blob/a73a1593651f47d4b83c6d19117ed5555f420eaf/IRs/Original-EVM-full-block-path.md#L27-L79)
starts at transaction 0; transaction 29's sender is also the fee recipient, so
its parent-state balance is not a substitute for its real transaction prestate.

This functional path needs no new tiling. Real load-balance measurements should
come from the resulting actual component visits and matrix/port work; neither
the all-definitions-once calibration nor the 397-body rejecting comparison is
a substitute for this block execution distribution. Proof batching, transport
and tiling choices can then be assessed without changing the statement.
