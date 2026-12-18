# Bounded ECRECOVER bridge and Shanghai compatibility gate

This is an implementation proposal, not a new worker, receipt schema, fork key
or proof. The checked input, Shanghai replay and reconstructed final root do
not turn the old message circuit into a Shanghai circuit or close missing
native calls. The first target is the block's two observed address-1 calls
(transactions 16 and 22), each with 128 input bytes and 32 output bytes.

## Reuse the owned native interface

The old relation enum has R1CS/mixed/field, Keccak and Mul256, with no ECDSA
accelerator. Its implemented native bodies cover identity, SHA-256, RIPEMD-160
and BLAKE2F. Recognizing an address does not implement its precompile.
[Relations](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/description.rs#L124-L143),
[native scope](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/IRs/Concrete-design.md#L162-L185).

Reuse CALL's actual packet
`[30, run, child, clock, address_low, address_mid, address_high32, gas, 0, 0, 0]`.
The authenticated child cold field 0x100 names input in suspended-parent RAM.
The new worker consumes these owned records, not a private native request.
[Launch and descriptor](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L214-L261).
Identity supplies the concrete descriptor-read, integer gas-debit, copy and
halt-16/resumption pattern.
[Identity worker/resume](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/IdentityPrecompile.lean#L21-L72).

The first worker requires address 1, input length 128, gas_in ≥ 3,000 and a
successful 32-byte recovery. Authenticate all bytes through exact unaligned
RAM windows or the existing copy engine, preserving strict timestamps. Bind
the receipt to those same bytes, write the result to stable child-owned RAM,
debit 3,000 with integer subtraction, then emit the ordinary successful halt
with that return-data view. Parent return/prefix copying stays unchanged; no
output may remain a borrowed parent-RAM view.

Other lengths, invalid-signature empty output and out-of-gas are unsupported
by this first worker. A general worker must separately implement input zero
padding/truncation, invalid signature's successful empty return and OOG failure.
This restriction must be checked, not inferred from a host output hash.

## Typed public receipt and deterministic recovery

Propose one fixed `NativeReceiptV1` tuple per worker visit:

```text
[tag, version=1, run, child, start_clock, end_clock, address=1,
 gas_in, gas_out, input_length=128, output_length=32, success=1]
 ++ input_words[16] ++ output_words[4]
```

It has 32 words. Interpret each consecutive 32-byte string as a big-endian
256-bit integer split into four little-endian 64-bit limbs; input chunks remain
in byte order. This is a reversible byte encoding matching the legacy word ABI.
The worker binds gas_out = gas_in − 3,000 to native control/halt, clocks to its
actual transitions, and output words to its RAM writes. Invocation identity is
`(run, child, start_clock)`; the outer verifier rejects duplicate identities and
requires the receipt run to equal its message admission's run.

Use a separately reviewed fixed tag. Candidate `0x4e41544956453031` has no
occurrence in the audited source search, but **is not reserved**. Before
allocation, inspect every first-port affine word in the exact prepared program
and establish disjointness, including selected tags; a fixed differing bit
suffices. Preserve the separate tag-2/public-marker protection. This is a
resource tag, not an arithmetic specialization or prover-selectable value.
[Existing disjointness check](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L103-L109),
[key construction/width bound](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L180-L219).

Add a typed receipt list to `MessageClaim`, emit it only in `final_boundary`,
and add one exact outgoing schema to `MessageProofBridge`. The existing claim
has no such field and accepts only twelve public schemas. The 32-word receipt
fits the current 60-source-word/64-bus-word limit; existing environment width
is already 46. Reconstruct its public rows/counts from the typed claim exactly
as for existing summary/events; add no arbitrary-packet escape.
[Claim/boundaries](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_witness.rs#L12-L46),
[fixed schemas](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L8-L101),
[public-row reconstruction](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L240-L288).

Before acceptance, the outer verifier executes address-1 recovery on every
receipt: raw 32-byte digest, complete v word (27 or 28), scalar-domain r/s, and
the exact 12-zero-byte/20-address-byte result. Do **not** reuse transaction
admission's low-s rule: ECRECOVER accepts high-s. If a library normalizes s to
n−s, invert recovery parity. Invalid recovery returns empty bytes, not a
fabricated 32-byte zero address.
[EIP-2's explicit distinction](https://eips.ethereum.org/EIPS/eip-2).

Every actual native worker emits one tuple; no private boundary supplies it.
Omission, duplication, changed bytes/gas or cross-child routing must fail the
outer check or resource argument. This requires a fixed new source/schema/key
and composed verifier, not a runtime flag. No tiling or in-IOP secp circuit is
needed. Publishing raw native bytes does not preserve their privacy.

## Minimal restricted-Shanghai key

Fix a restricted-Shanghai program/key digest and admission/metadata validator.
The proof-bound counts and matrices, not the observed host trace, enforce its
domain on every path, including failure and rollback. This is fail-closed
coverage, not general Shanghai refinement.

1. Exclude post-Shanghai 0x1e (CLZ), 0x49/0x4a (blob getters) and
   0x5c/0x5d/0x5e (transient storage/MCOPY); retain Shanghai PUSH0 (0x5f).
   Fixed distinct workers can have count zero; pooled workers need selector
   constraints. BASEFEE/BLOBBASEFEE share one such worker.
   [Shared selector](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/Environment.lean#L14-L44),
   [CLZ path/cost](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L22-L50).
   Specialize defined-opcode and every successor/fault test consistently;
   deleting optimistic workers alone does not fix opcode availability.
   [Table](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L12-L17),
   [completed-next-fault use](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L68-L89).
2. Specialize child/root native dispatch to Shanghai addresses 1–9. Current
   1–17/256 recognition would misclassify ordinary Shanghai accounts. Reject
   invoked natives without a real body or checked receipt; this block needs 1.
   [Current predicate](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L22-L27).
3. Exclude EIP-7702 prelude/resolution. Delegate-worker zero counts need the
   shared resolver's selector/output restriction or an explicitly authenticated
   no-designation domain, not a caller's property hint. Both root and child
   selectors contain this behavior.
   [Root](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/RootCallResolution.lean#L21-L49),
   [child](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L63-L94).
4. For the first no-create/no-selfdestruct domain, bind raw transaction kind
   to CALL admission, exclude all CREATE/CREATE2/SELFDESTRUCT workers and other
   relevant lifecycle writers, and keep real zero lifecycle initialization and
   closure. Then the terminal's later destroyed ⇒ created rule is inactive;
   the host reporting no opcode 0xff does not establish that invariant.
   [Actual terminal](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/TrieAccountValue.lean#L69-L100).
5. Outer accounting uses Shanghai rules: no blob/type-4 transaction, no
   authorization refund baseline, no EIP-7623 calldata floor. Derive exact
   Berlin/Shanghai warmth, including native addresses 1–9 and warm coinbase.
   Audit used matrices for the 63/64 CALL cap, stipend, access costs, memory
   price, SSTORE originals/current values and EIP-3529 refunds. This remaining
   opcode/gas audit cannot be replaced by a final-root match.

Relevant later differences include
[SELFDESTRUCT](https://eips.ethereum.org/EIPS/eip-6780),
[delegation](https://eips.ethereum.org/EIPS/eip-7702),
[CLZ](https://eips.ethereum.org/EIPS/eip-7939) and
[calldata floor](https://eips.ethereum.org/EIPS/eip-7623).
The bounded implementation gate is a fixed restricted key, one owned native
worker, one typed receipt/schema, a real outer recovery checker, and both
receipt-bound CALL/return witnesses. Reject changed digest/v/r/s/result/gas,
omitted/duplicate/cross-child receipts, forbidden shared selectors and
fork-mismatched admission; include high-s success. No native replay, theorem
or benchmark was run for this proposal.
