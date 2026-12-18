# Actual verifier-only gate for the two-message aggregate

The fixed-key consumer accepted the genuine 252,801-byte aggregate proof for
message cuts 0 and 2, then rejected the same proof after changing the last
public claim's unused gas. The typed statement is reconstructed from public
claims and counts. Neither witness frames, a prover nor a producer acceptance
flag enter this verification path.

The existing original 897-source / 910-bridge Rs64 key and one-entry boundary
are unchanged. Both started children exited 0 and were reaped. Four workers
and the existing 24 GiB combined address-space cap were used. The single
correctness gate measured verification at 183.67 ms; this is not a benchmark.

[Verification](verification.json) and [manifest](manifest.json) retain the
exact proof/input/source/runtime/output hashes and actual commands. The
[driver](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/benchmarks/real-transactions/verify_message_batch.rs#L1-L130)
and [bounded runner](https://github.com/morgana-gpt/zoltraak/blob/460ec0377163a46879388b661c2dcaeddc5f2972/benchmarks/real-transactions/verify_message_batch_run.py#L1-L293)
were compiled and run from integration commit
`a603539aa2a37b407f2eb8c09c132d16b125fc28` without rebuilding the frozen core.

This aggregate omits transaction 1 and verifies no state transition between
its two cuts. Signed admission, fee settlement, receipts/bloom, withdrawals,
header commitments and complete Osaka block validation remain separate work.
