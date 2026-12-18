# Actual transaction-2 input reconstruction

The indexed extractor passes for transaction 2 of the pinned Shanghai block.
It first applies the exact committed state deltas of transactions 0 and 1,
checking each settled phase root. It then reconstructs the selected P2/Q2
message cut and reverses/applies the exact fee settlement as a roundtrip.
Parent account balances are never substituted for the selected current state.

The resulting candidate provider contains eight accounts, 16 storage slots,
six nonempty code images and 231 authenticated path preimages. Account
`before` values belong to P2, and `after` values to Q2. Code bytes, account
membership/nonmembership, storage original/current values and selected
trace/resource identities pass the strict checks.

This is input reconstruction without EVM re-execution, physical component
frames, private history clocks, allocator assignment or a message proof.
The next gate runs the indexed component driver against these inputs.

[Manifest](manifest.json) and [summary](summary.json) record the exact source,
input/output hashes and roots. The output remains on HDD outside Git at the
path recorded in the manifest. The bounded attached extraction exited 0 and
was reaped; peak RSS was 55,796 KiB.

The [indexed extractor](../message_trie_inputs.py) requires
`--transaction-index 2`, the pinned bundle/facts/phases, selected
`state-delta-02.json`, `resource-advice-02.json`, `transaction-02.json`, and
`--prefix-deltas-dir` containing the exact prior deltas. The original tx0
extractor and claim helper remain unchanged.
