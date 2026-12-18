# Pinned block input authentication

The input checker authenticated the retained Ethereum Shanghai block 18,884,864
inputs in 7.80 seconds. This is input authentication, not execution validation
or a Zoltraak block proof. Exact source and bundle hashes are in [audit.json](audit.json).

Checks passed for both canonical header hashes and their parent link, header
number/timestamp/gas-limit rules, parent-derived base fee, all 30 signed-envelope
hashes, the transaction trie, the 16-withdrawal indexed trie, all 67 supplied code
hashes, 113 parent account proofs with 372 storage proofs, and 113 target account
proofs with 191 storage proofs. The combined witness has 3,455 distinct trie nodes.

The derived parent-account sidecar has SHA256
`ce5aa71682aa29c1e5ab4f8499bb4175d7d60d9c46c288f7d76122db950df407`.
It is an authenticated host-replay input. A block verifier must perform these
checks itself or bind their verified result; it cannot trust admission flags.

Sender recovery, transaction admission/execution/fees, receipt root and bloom,
the parent-to-target state transition including unchanged subtrees, and
withdrawal balance updates remain separate replay checks. Endpoint membership
proofs alone establish no execution or component occupancy.

The subsequent [actual host replay](../../rsp-host-replay-v1/README.md)
passed transaction recovery/admission/execution, gas, receipts and bloom.
The independent [full state-root check](state-root-check.json) applied its
99-account/191-slot final delta to the authenticated parent and matched the
header root, preserving unopened subtrees. The separate
[ordered prefix check](prefix-roots.json) applies each of the 30 committed
transaction deltas, then all 16 withdrawals, and reaches the same root. These
prefix roots are host-derived settled states, not post-prepayment message roots
or separately committed chain facts. None of these results generates RCS frames
or proves the block with Zoltraak.

```sh
python3 benchmarks/real-transactions/audit_block_input.py \
  --bundle /path/to/rsp-mainnet-18884864.json \
  --output /fresh/external/output
```

Corpus bytes and the generated sidecar are not vendored. See the retained
[corpus provenance](../../../../IRs/Real-transaction-corpus.md).
