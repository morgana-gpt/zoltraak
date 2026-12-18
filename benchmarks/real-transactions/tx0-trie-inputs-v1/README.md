# Checked candidate tx0 trie inputs

The pinned Python extraction passed without EVM re-execution. It reconstructs
S0 → P0 by actual prepayment/nonce arithmetic and S0 → settled S1 → Q0 by the
committed transaction delta and reverse fees. All four roots match accepted
phase 0, and settlement of Q0 reproduces S1.

| Candidate input data | Count |
|---|---:|
| Selected root/context/operand/delta accounts | 8 |
| Actual storage slots | 20 |
| Observed SLOAD/SSTORE accesses | 53 |
| Nonempty actual code images | 6 |
| Deduplicated account/storage path preimages | 267 |

The complete 403,880-byte data file remains outside Git:
`/home/codex/work/evm-message-proof-artifacts/block-path/tx0-trie-inputs-v1/tx0-trie-inputs.json`.
SHA256: `242eed96bd2f8c60c07e0f03aae5d6c21715bc44dec20575be5cb23c5350b412`.
`manifest.json` pins all six input hashes and exact roots. `summary.json`
pins source/helper hashes, raw output/provenance/log hashes and the checked
command. The three CSV files inventory accounts, slots and code hashes without
copying raw trie nodes or code images.

Checked source: [root reconstruction](https://github.com/morgana-gpt/zoltraak/blob/722be70f592b7cbafa77aa4bb5273af9974517c8/benchmarks/real-transactions/tx0_trie_inputs.py#L193-L262),
[strict trie queries](https://github.com/morgana-gpt/zoltraak/blob/722be70f592b7cbafa77aa4bb5273af9974517c8/benchmarks/real-transactions/tx0_trie_inputs.py#L134-L190)
and [data export](https://github.com/morgana-gpt/zoltraak/blob/722be70f592b7cbafa77aa4bb5273af9974517c8/benchmarks/real-transactions/tx0_trie_inputs.py#L293-L363).
Missing proof nodes reject; zero is accepted only through authenticated
nonmembership or an authenticated empty trie. Nonempty code bytes are checked
against their actual Keccak hashes. Cached snapshot originals and the first
cached current value are cross-checked; values themselves come from the trie.

`account.before` is P0, `account.after` is Q0. P0 balance is not current CALL
balance after generated transfers. Slot `original_value` is checked at S0;
`initial_current` and `final_current` are queried at P0/Q0. No new circuit owner,
code handle, epoch or clock is assigned. The already accepted candidate-message
admission is copied with its existing labels, without upgrading its authority.
Inline-node bytes are deduplicated by content digest, not falsely advertised
as hashed-child references.

Run source commit 722be70f592b7cbafa77aa4bb5273af9974517c8 with the six paths in
the manifest, using `--bundle`, `--facts`, `--phases`, `--delta`, `--resources`,
`--trace` and a fresh external `--output` directory. Changing source commit or
absolute input paths changes recorded provenance and therefore the output
hash; root/value reproduction must still agree. The extraction used four-CPU
affinity and a 24 GiB address-space cap. Session 1382 and its child exited 0
and were reaped before releasing the native slot.

These are candidate witness input data. They are neither accepted private
resource endpoints nor a standalone execution/message/block proof. Recorded
seconds describe one Python extraction, not EVM or prover throughput.
