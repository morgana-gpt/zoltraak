# Fastest full-block path and the load-balancing decision

The base execution RCS targets Osaka. The Shanghai block below is a historical
pipeline/occupancy pilot with a deliberately restricted key, not a change of
the implementation target. [Actual fork rules and remaining coverage](Osaka-scope.md)
separates those two scopes.

The immediate target is the original 897-component EVM pipeline on the pinned
30-transaction Ethereum Shanghai block 18,884,864, with 4,266,500 gas and 16
withdrawals. Reusing that broader implementation avoids finishing the newer
415-source rewrite before obtaining real block data. Neither catalogue
currently validates signed full blocks by itself.
The checked restricted source keeps those 897 IDs and appends one ECRECOVER
worker at ID 897; its source directory therefore has 898 definitions.

## Current validation boundary

The message proof starts after transaction preparation. It takes an admitted
message and proves the transition from its prepared account root Pᵢ to its
message-result account root Qᵢ. A block verifier must also derive Pᵢ from the
signed transaction and the preceding settled account root Sᵢ, then derive
Sᵢ₊₁ by applying fees and refunds to Qᵢ. These are distinct obligations.

| Remaining acceptance work | Existing pieces and exact gap |
| --- | --- |
| Signed admission | Canonical decoding/recovery and partial type-2 word-DSL header checks exist. The complete signature, nonce, balance, fee, calldata, environment and warm-set checks are not yet connected to the message proof. |
| Ordered state and fees | Authenticated trie/account update utilities exist. The forward Sᵢ→Pᵢ→Qᵢ→Sᵢ₊₁ consumer now passes the actual first two transactions. Complete block coverage remains open; reference deltas and candidate phase roots are not acceptance evidence. |
| Receipts, withdrawals and headers | The historical reference replay checks the complete block. Construction from proof-bound message results, exact log bytes and forward fee roots remains to be connected to the receipt/bloom, withdrawal, state-root and header checks. |
| General Osaka coverage | Type-4 authorization processing and its refund baseline, blob admission/block rules, post-refund calldata-floor settlement and fork-required system transitions are not composed. Existing gas-cap/floor arithmetic is only part of that work. |
| Native execution | Original BN254, BLS, KZG and P256 handlers are missing. The bounded ECRECOVER worker and outer recovery checker exist; genuine full-message integration is being gated. |
| All-message witness/proof coverage | Selected real messages and aggregates pass. The ordered 30-message witness set under one key, followed by the outer acceptance conjunction, is incomplete. |

Code/storage trie authentication already runs inside message execution; it
does not need to be replaced by the outer transaction accounting. The
[implementation map](Original-EVM-outer-verifier-implementation.md#existing-functions-versus-required-glue)
identifies reusable functions and missing connections. The
[Osaka scope audit](Osaka-scope.md#coverage-and-composition-still-required)
separates fork intent from completed coverage. Consensus authentication of
the parent/payload is an external premise for execution-block validation.

The current performance baseline is **the original single tiling with Rs64**.
Secondary tiling/chiplet transport optimization is paused while the actual
block path and its weighted occupancy/IOP measurements are completed.

## Delivery order

1. **Reproduce the real block offline.** Authenticate parent/header/body and
   MPT/code inputs; recover senders; execute original signed transactions in
   order with normal nonce, fee and intrinsic-gas checks; apply withdrawals;
   compare gas, typed receipts, bloom and the complete updated state root.
   Missing state or legitimate BLOCKHASH history is a data gap, not a zero.
   This gate has passed for the pinned block: input authentication, all 30
   signed transactions, gas/receipts/bloom/body checks, and the independently
   reconstructed complete state root. The sparse update applied 99 touched
   accounts and 191 storage writes; no account deletion/storage reset occurred.
   This is reference execution, without a Zoltraak proof.
   [Input evidence](../benchmarks/real-transactions/results/2026-12-18-input-audit/audit.json),
   [actual host work](../benchmarks/real-transactions/rsp-host-replay-v1/README.md),
   [complete state-root check](../benchmarks/real-transactions/results/2026-12-18-input-audit/state-root-check.json).
   Sequentially applying all 30 transaction deltas and then the 16 withdrawals
   also reaches that exact root. [Derived prefix roots](../benchmarks/real-transactions/results/2026-12-18-input-audit/prefix-roots.json)
   expose the actual settled prefix states for witness integration. They are
   not independent chain commitments or post-preparation message roots.

2. **Generate the original components from that execution.** Start with the
   actual transaction-0 prefix. Add conformation/input gatherers and a shared
   resource ledger; reuse existing code/scanner, copy/hash, trie and boundary
   jobs. Existing Program::run records physical frames and pure callees, but
   MessagePlan accepts an explicit recipe rather than interpreting bytecode.
   Generalizing that execution-to-witness bridge remains the main frontend work. Record
   unsupported operations at their actual location; do not use a synthetic
   replacement for the prefix. [Exact APIs and gates](Original-EVM-full-block-path.md).

   The first actual message witness and complete old-single-tiling Rs64 proof
   now pass for transaction 29, an empty-code value transfer. Its admission
   root includes the real preceding transaction prefix, nonce increment and
   gas prepayment; its output root precedes fee settlement. It has 1,720
   component visits and no opcode steps. A locally valid forged old-root
   frame produced a proof that the verifier rejected. This closes one real
   message boundary. The contract-message checkpoints below extend the
   bytecode-to-component path; remaining transactions still need witnesses.
   [Actual proof, geometry and scope](../benchmarks/real-transactions/tx29-message-v1/README.md),
   [all 30 preparation/message/settlement boundaries](../benchmarks/real-transactions/message-accounting-v1/README.md).

   Resource capture also passes for all 30 transactions: 19,109 resource
   steps, exact aligned memory bytes, storage before/after values and every
   child input/output and parent resumption. Execution, receipts, refunds
   and state deltas remain identical to the accepted host replay. These are
   advice for the component-input gatherer, with circuit history clocks and
   complete resource closure still to be generated.
   [Resource observations and exact comparison](../benchmarks/real-transactions/resource-advice-v1/README.md).

   Transaction 0 now has a complete witness and accepted old-single-tiling
   Rs64 message proof: all 4,821 opcode steps, 12 child calls/returns, seven
   logs, storage journals, root completion and the typed P0→Q0 boundary.
   No private packet endpoints remain. The actual message has 21,062 component
   visits across 194 active definitions. Of those, 38 definitions have fewer
   than five visits; they account for 6.58% of retained Boolean pack capacity.
   This is one complete contract message, not whole-block occupancy or a
   signed-transaction proof. Its restricted-Shanghai replay and a new proof
   under the native-aware 898-component key also pass: the raw recipe, all
   original counts and ordered resource/call tuples are preserved, while
   physical frames are regenerated. Next, parameterize the same
   execution-to-witness path for the remaining messages and close the two
   actual ECRECOVER children under the guarded source.
   [Complete contract-message proof and occupancy](../benchmarks/real-transactions/tx0-message-v1/README.md),
   [guarded-key replay and proof](../benchmarks/real-transactions/tx0-guarded-message-v1/README.md),
   [earlier child-return checkpoint](../benchmarks/real-transactions/tx0-child-return-v1/README.md),
   [journal provenance](../benchmarks/real-transactions/tx0-journal-v1/README.md),
   [first CALL and provider provenance](../benchmarks/real-transactions/tx0-call-entry-v1/README.md).
   [Remaining helper phases](Original-EVM-tx0-remainder-map.md),
   [all actual CALL-family sites](Original-EVM-tx0-call-sites.md) and
   [remaining arithmetic/terminal families](Original-EVM-tx0-remaining-families.md)
   identify existing implementations and concrete frontend changes.

   Indexed transaction-2 input reconstruction also passes after strict replay
   of the preceding two settled state deltas. It supplies eight accounts,
   16 storage slots and six code images at the selected P2/Q2 roots, without
   assigning private history clocks or reusing parent balances as current
   state. Its indexed component driver now also closes the complete 4,513-step
   message, with 12 child calls/returns, 19,047 visits and no private endpoints.
   Initial allocator 295 continues the actual transaction-0 frontier. One
   genuine proof of the two messages now passes under the unchanged key, with
   allocator 1→295→553 and one entry. Merging removes 18.51% of their separately
   retained pack capacity; merged padding is 16.58%. That pair omits
   transaction 1 and is not a contiguous or block proof.
   [Indexed state/code/storage input evidence](../benchmarks/real-transactions/indexed-inputs-tx02-v1/README.md).
   [Complete indexed message witness](../benchmarks/real-transactions/indexed-message-tx02-v1/README.md).
   [Accepted two-message aggregate and geometry](../benchmarks/real-transactions/message-pair-0-2-v1/README.md).

   The corrected source also closes the complete 7,432-step transaction-1
   message, including real cold accesses, CALL growth, nonempty value entry,
   one empty transfer and a 64-byte root RETURN. Its allocator continues
   295→532 with 21,522 visits across 209 definitions and no private endpoints.
   The old 0/2 raw recipes replay under this source with unchanged public
   claims/counts/ordered resource tuples. One guarded single-tiling Rs64 proof now also passes for consecutive
   admitted-message cuts 0 and 1, with allocator 1→295→532 and one entry.
   Its intervening fee/prepayment transition remains outside the proof.
   [Complete transaction-1 witness](../benchmarks/real-transactions/indexed-message-tx01-v1/README.md),
   [resolver regression evidence](../benchmarks/real-transactions/resolver-replay-v1/README.md),
   [consecutive admitted-message aggregate](../benchmarks/real-transactions/message-prefix-0-1-v1/README.md).

   The next actual transaction-3 witness now closes all 11,426 trace positions,
   including five bucket-3 divisions and 27 constrained 256-bit MULMOD calls.
   Its 30,390 visits and allocator 790→1,110 extend the retained 0/1/2 prefix.
   The corrected guarded verifier-only consumer and separate canonical
   signature recovery of all 30 signed envelopes also pass. These close
   specific integration gates; complete transaction/block acceptance remains
   unfinished.
   [Transaction-3 witness](../benchmarks/real-transactions/indexed-message-tx03-v1/README.md),
   [guarded final-verifier gate](../benchmarks/real-transactions/guarded-verifier-only-v1/README.md),
   [actual signed-envelope recovery](../benchmarks/real-transactions/signature-decoder-actual30-v1/README.md).

   The outer consumer now also passes the actual guarded 0+1 prefix: exact
   proof verification and signed recovery, authenticated preparation, forward
   fees/refunds, proof-bound log/output bytes, canonical prefix receipts and
   the withdrawal-list commitment. The next state is computed S₂, not a root
   copied from a phase/delta file. It remains a two-transaction result.
   [Actual forward-prefix evidence](../benchmarks/real-transactions/outer-prefix-0-1-v1/README.md).
   The additive EXP recipe API rebuild preserves the fixed key and accepts
   the exact earlier proof; source/core changes are limited to serialization
   and dispatching the existing arithmetic coordinator.
   [API/runtime compatibility evidence](../benchmarks/real-transactions/exp-api-runtime-v1/README.md).

3. **Measure real component geometry before more transport work.** Export
   counts from generated, locally validated frames, including helpers,
   providers and boundary adapters. Count actual retained Boolean packs and
   all matrix/packet terms, not just opcodes or static gate totals. Aggregate
   per-transaction counts across the real ordered block; this geometry
   calculation does not itself assert one authenticated batch.

   [The implemented frame metrics exporter](../benchmarks/real-occupancy/frame-geometry.md)
   now compiles and passes its sparse-matrix/Boolean-retention oracle. An
   unchanged constructed CALL/storage recipe regenerated and fully validated
   under the exact frozen compiler yields 79,939 nominal packs and 49,345
   retained packs. This verifies the measurement path, not real-block
   occupancy. Archived physical frames from another layout were rejected;
   they were not padded or reinterpreted.

   The aggregate boundary builder is implemented: it combines claims under
   one entry, uniquely addresses public rows, checks distinct run ownership
   and concatenates one continuous allocator stream. With the actual
   transaction-29 claim, its statement equals the single-message statement
   and the complete proof passes. A positive proof combining actual messages
   0 and 2 also passes with its intermediate allocator canceled internally.
   Remaining messages still need witnesses and full outer composition.
   Separate transaction proofs are a functional
   fallback; they reset the batches and cannot measure the desired
   cross-transaction occupancy. No new tiling is needed for the aggregate.
   [Aggregate boundary contract](Original-EVM-block-batching-boundary.md).

4. **Close the block statement around the existing message proofs.** The
   fastest prototype uses an explicit deterministic outer verifier for raw
   signed envelopes, authenticated prepayment/fees, exact log bytes/receipts,
   withdrawals and header commitments. It actually verifies those checks;
   trusted admission flags are insufficient. It may be non-succinct and is
   not claimed to preserve zero knowledge. Each message proof is linked at
   its real post-preparation root, with fee transitions between messages.
   [Typed composition and accounting](Original-EVM-block-composition.md).

The original fixed later-fork circuit key cannot simply be labeled Shanghai.
Fork-sensitive gas/opcodes, destruction and native dispatch need a correct
specialization or an explicitly checked compatibility domain. An unsupported
precompile that is actually invoked needs an implementation or a specified,
proof-bound deterministic native adapter. A successful reference replay does
not establish either obligation. This actual execution has two ECRECOVER
precompile calls (transactions 16 and 22), so native support is a concrete
gap, rather than only a hypothetical concern. No CREATE, CREATE2 or
SELFDESTRUCT executes in this block; a compatibility argument must still bind
the allowed domain in the actual circuit/proof statement.
[The concrete native/fork bridge plan](Original-EVM-native-fork-bridge.md)
specifies a small ECRECOVER success body, one typed public input/output/gas
receipt, and deterministic outer signature recovery. The new guarded source
and native worker now compile: full original-equation/port correspondence,
unchanged Rust tail and receipt-tag separation pass. Two fragments with actual
native bytes pass local checks and the public outer recovery checker. Their
owners/clocks are conditional fragment context; complete CALL/return message
proof binding remains open. Guards add 2.332% to the original source row sum;
this is a static cost, not a proving-time estimate.
[Checked source costs and exact limits](../benchmarks/real-transactions/ecrecover-checked-v1/README.md).
Transaction admission's low-s rule must not be imposed on ECRECOVER; the
separate host checker also passed an equivalent high-s input, while this
public fragment gate used the two actual low-s signatures.

## The measurements that decide whether to keep the old transport

For component i, collect its actual visits nᵢ, Boolean rows Gᵢ, witness bits
Bᵢ, complete matrix terms Mᵢ and special/native work. Nominal Boolean pack
capacity is P = Σ Gᵢ ceil(nᵢ/64), versus L = Σ Gᵢ nᵢ live scalar rows.
Also report the data-dependent retained-pack count: all-zero A/B/C rows can
be elided, so P is not a timing or memory result.

The cold tail is bounded additively: 0 ≤ 64P − L ≤ 63 Σ_active Gᵢ. Its relative
importance can fall on realistic blocks even if a small message is badly
underfilled. Measure total IOP and its nonlinear, contraction/permutation and
transport stages on the same real frames; keep witness generation and
commitment/PCS separate. Report heavy contributors and the share from
components visited at most 1, 4, 16 and 64 times.

The first real transaction-29 witness has 35 of 76 active definitions at
1–4 visits. They account for 17,026 of 33,250 retained row-pack capacity
(51.2%). The cold tail is substantial for that message. This is an
empty-code transfer's call/state-proof work, rather than a block sample;
only the aggregate block frames can establish the block's cold-tail share.

The retained constructed CALL/CREATE/revert and unscaled storage witnesses
show 1.9–27.4% nominal occupancy. The old large repeated benchmarks show
99.5–100% because they deliberately repeat closed workloads. These are useful
controls, not signed-block distributions. [Exact control data and limits](../benchmarks/real-occupancy/README.md).

The actual host block trace has 288,527 opcode steps over 125 opcode byte
values: 82 byte values occur more than 64 times and account for 287,523 steps
(99.65%). The remaining 43 account for 1,004 steps. This demonstrates that
the real workload differs sharply from the once-each stress test. It does
not identify checked conformations, count their helpers, weight them by rows,
or establish RCS occupancy. Those are the missing measurements in step 3.

There is already a useful **conditional nominal bound**. The block executes
66,864 PUSH1–PUSH32 instructions. The original representation has exactly three
pooled PUSH workers, each with at least 2,438 Boolean rows; its generic fault
worker does not impersonate a PUSH dispatch.
[PUSH constructors](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/Push.lean#L16-L98),
[shared fault](https://github.com/morgana-gpt/zoltraak/blob/c7d1865a60c506b88f20bc9905af337a88a29d97/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L211-L218).
If a genuine trace-to-worker witness for this fixed 897-source catalogue is
proved in one aggregate, then L ≥ 2,438 × 66,864 = 163,014,432. Combining this
with the entire catalogue's row sum 931,121 gives P/(L/64) ≤ 1.359850, even
before counting live work from every other opcode/helper. Thus nominal
64-lane capacity overhead is at most about 36% under those assumptions.
PUSH0 is excluded. New boundary/fork/native rows must be added to the row sum.
[Reproducible calculation and assumptions](../benchmarks/real-occupancy/results/2026-12-18/push-capacity-bound.json).

This is not a retained-work or IOP-time bound: zero-row elision changes the
relative contributions, and linear/permutation/native work is separate. It
also does not apply when transactions are proved independently. It is useful
evidence for measuring the old aggregate backend first, rather than treating
the once-each catalogue's inflation as a real-block forecast.

If the real cold tail is small, retain the old single-tiling Rs64 backend. If
only a few large cold families dominate, first consider reuse of a shared
checked helper or consolidation of conformations. Splitting a body into many
distinct cold components does not improve batching. Revisit the new transport
only against that same workload and include its extra transfer/linear work.
The all-definitions-once stress comparison is an upper-tail calibration, not
evidence that secondary tiling is necessary for a real block.
