# Proof-bound forward accounting for the actual first two transactions

The outer consumer now verifies the actual guarded 0+1 aggregate proof,
recovers the exact signed-envelope senders and derives transaction preparation
and fees forward from authenticated account-trie paths. Its command has no
reference trace, phase, state delta or reference-receipt input.

For each transaction, the computed post-prepayment root equals the verified
message's Pᵢ. Fees and refund limits use its verified Qᵢ, unused gas and refund
counter. The computed settled S₁ feeds transaction 1's nonce/prepayment checks.
The resulting S₂ is
`0xaa1a306cb619a88536097d94da76388bb2bdb746ac33ede6a371704ca99e6b33`.
Cumulative charged gas is 291,706 (139,116 then 152,590).

The same consumer checks exact log/return byte preimages against verified
public hashes and constructs typed receipts, their blooms and a prefix receipt
root. It checks the exact withdrawal-list commitment but does not apply
withdrawals before S₃₀. There are zero native rows, so no native crypto call is
claimed. Both attached proof/signature children exited 0 and were reaped.

[Actual commands and pins](outer-manifest.json),
[forward roots and arithmetic](forward-accounting.json),
[public-byte results](public-byte-completion.json) and
[candidate-byte provenance](preimage-provenance.json) retain the evidence.
Candidate log bytes come from pinned observations and must match the proof;
no reference status, gas or receipt supplies authority.

This closes two transaction-accounting links around real message proofs. It
is not a full-block result, full-header receipt comparison, final withdrawal
state root, Osaka validation or formal EVM semantic-equivalence theorem.
