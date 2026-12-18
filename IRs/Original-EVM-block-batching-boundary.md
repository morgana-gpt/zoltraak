# One fixed-key proof for the ordered message batch

The checked adapter is implemented. Separate message proofs remain a
functional fallback, but their independently rounded instance counts do not
measure one block proof's occupancy.

`MessageProofBridge` now provides `statement_many` and `extend_frames_many`;
`prepare_many` validates the original witnesses and their complete aggregate
boundary before adding one entry and the public transport frames.
[Aggregate preparation](https://github.com/morgana-gpt/zoltraak/blob/b130fdabaa6ee1776f2253265a7c6ac0d9969eae/src/programs/evm/message_proof.rs#L480-L507),
[allocator/run boundary checks](https://github.com/morgana-gpt/zoltraak/blob/b130fdabaa6ee1776f2253265a7c6ac0d9969eae/src/programs/evm/message_batch.rs#L20-L74),
[checked per-component concatenation](https://github.com/morgana-gpt/zoltraak/blob/b130fdabaa6ee1776f2253265a7c6ac0d9969eae/src/programs/evm/message_batch.rs#L76-L122).

With the actual transaction-29 message as its single member, the aggregate
API produces the same statement as the single-message API and its full Rs64
proof passes. A repeated-run batch is rejected. There is not yet a positive
proof containing multiple actual transaction messages.
[Actual-message proof evidence](../benchmarks/real-transactions/tx29-message-v1/README.md).

The implementation follows these rules:

1. Fix the ordered message-claim array by the outer block verifier's exact
   transaction-index set. For each claim derive the real admission and state
   roots through `Sᵢ → preparation → Pᵢ → message → Qᵢ → fees → Sᵢ₊₁`.
   These outer checks remain mandatory; a batch adapter certifies none of
   nonce, prepayment, refund or fee arithmetic by itself.
2. Concatenate original frame lists **per physical component**, keeping their
   exact values and within-message order. Sum visit counts with checked u32
   arithmetic. Compile one fixed library/key and run one pack/prove invocation;
   do not prove each transaction and merely add its statistics afterward.
3. Keep exactly one bridge entry frame/count and the existing fixed entry
   record. The backend has one external entry token, not one per transaction.
   Each real root begin consumes its own public message-89 authorization.
   [Bridge entry](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L202-L218),
   [backend entry/read-once products](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/verifier/product.rs#L19-L41),
   [root authorization consumer](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/RootAdmission.lean#L46-L98).
4. Reconstruct every authorized public schema row from the claim array at
   unique consecutive read-once addresses. Derive adapter counts from these
   rows, never accept them from prover metadata. Keep each run's roots,
   environment, literal inputs, summary, events and future native receipts.
   Reject duplicate runs/generations and unauthorized reused owner ranges;
   the current normalizer's input-owner check alone is not a complete audit of
   all resource owners.
5. Retain one runless allocator stream. Require each final next-owner to equal
   the next message's initial next-owner, and ensure allocated ranges exclude
   admitted immutable-provider reservations. Emit only the first initial and
   last final allocator as external public boundaries. Intermediate equal
   endpoints cancel internally; do not expose independent private seeds or
   let a new run reset freshness. The current single-claim API exposes both
   endpoints for every message; the aggregate filters the internal endpoints.
   [Current endpoints](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_witness.rs#L23-L46).
6. Validate the combined local frames and complete resource multiset against
   precisely that aggregate boundary. Independent validation of each source
   witness is useful for debugging, but it does not replace this aggregate
   closure/freshness gate. Do not admit unfinished RAM/KV/root/native packets.
   [Existing exact multiset check](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_witness.rs#L97-L135).

Only after multiple actual message witnesses have been combined can the
one-proof component counts determine cross-transaction Rs64 lane occupancy.
The checked multi-claim builder is available; the missing execution work is
the genuine bytecode/resource frame ledger and a positive multi-message gate.
Transaction admission, intermediate fees and native cryptographic checks
remain outer-verifier obligations under the companion composition plans.
