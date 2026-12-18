# One fixed-key proof for the ordered message batch

This is a source-only adapter proposal. Separate message proofs are the
shortest functional fallback, but their independently rounded instance counts
do not measure one block proof's occupancy.

The current `MessageProofBridge` is single-claim: `statement` and
`extend_frames` each take one `MessageClaim`, and `prepare` validates one
witness before calling them. `normalize_batch` checks fresh runs, generations
and immutable-input owners, but constructs no aggregate proof statement.
[Single-claim APIs](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L259-L309),
[single prepare](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_proof.rs#L320-L343),
[batch normalizer](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/admitted_message.rs#L293-L307).

No new general protocol abstraction is needed. Add explicit `statement_many`
and `extend_frames_many` operations to the same fixed bridge, with these rules:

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
   endpoints for every message, so this filtering is an actual adapter change.
   [Current endpoints](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_witness.rs#L23-L46).
6. Validate the combined local frames and complete resource multiset against
   precisely that aggregate boundary. Independent validation of each source
   witness is useful for debugging, but it does not replace this aggregate
   closure/freshness gate. Do not admit unfinished RAM/KV/root/native packets.
   [Existing exact multiset check](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/src/programs/evm/message_witness.rs#L97-L135).

Only after this construction has an actual generated witness can the one-proof
component counts determine cross-transaction Rs64 lane occupancy. The public
read-once boundary and schemas already provide the necessary transport form;
the missing item is the small checked multi-claim builder and genuine frame
ledger, not a new tiling. This proposal changes neither the trusted transaction
admission boundary nor the fork/native obligations in the companion plans.
