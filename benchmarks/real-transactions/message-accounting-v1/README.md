# Actual transaction preparation, message and fee boundaries

For transaction i, S_i is the settled state before the transaction, P_i the
state after irreversible nonce/gas preparation, Q_i the state after message
execution and rollback/cleanup, and S_(i+1) the state after fee settlement.
The generator constructs the actual S_i → P_i and Q_i → S_(i+1) account updates
and supplies Q_i as reference-execution advice for component witness generation.
It does not replace the required message execution proof.

All 30 phase calculations passed, including maximum-fee affordability,
effective-price prepayment, raw refund/cap, nonce and fee transfers. Equal
sender/beneficiary addresses are coalesced before updating the trie. Applying
the complete settled deltas and then the 16 withdrawals reproduces the exact
target header root.
[Account arithmetic](https://github.com/morgana-gpt/zoltraak/blob/b1afff8673b0b8c9994a595b8f04414b17007766/benchmarks/real-transactions/derive_message_boundaries.py#L177-L227).

The new inspector records refund counters before Revm's final refund cap.
Transaction 26 demonstrates the distinction: raw counter 42,600, settled refund
38,695. The message claim must bind 42,600; the outer fee calculation applies
the cap. For transaction 29 both are zero, with 11,000 unused execution gas.

The instrumented replay retained exactly the original transaction fields,
state deltas and final account changes; only host timing and the added 358
call-completion counters differ. [summary.json](summary.json) pins every source,
input and per-transaction hash plus all four roots for each transaction.

The generator uses the authenticated sparse trie and fails on absent/empty
fee-actor ambiguity during reverse settlement. Its signed-sender authority
comes from the independently verified replay. The final composite verifier
must perform raw admission checks and verify each actual message proof; a host
root match or a candidate phase record is not an execution proof.
