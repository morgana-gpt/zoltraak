# Actual all-30 historical accounting gate

The conditional execution/accounting path for Ethereum block 18,884,864 now
passes all 30 messages. The outer consumer independently reconstructs the
typed statement and verifies the actual 336,321-byte original-single-tiling
Rs64 proof. It then recovers all 30 signed-envelope senders and checks both
ECRECOVER receipts on the exact verifier-exported public bytes. All three
attached children exit 0 and are reaped.

Starting from the authenticated parent account root, it computes each signed
transaction's nonce/prepayment root Pᵢ, compares it with the verified message
claim, then applies refunds and fees forward from its proved Qᵢ to Sᵢ₊₁.
No phase file, host state delta, reference gas/status or reference receipt
supplies authority. The cumulative charged gas is 4,266,500.

The consumer checks 123 log preimages and all 30 output preimages against
proof-bound hashes, constructs canonical typed receipts and their bloom, and
matches the complete header receipt root, bloom and gas. It checks the exact
16-withdrawal commitment, applies withdrawals after S₃₀ and matches final root
`0x1b38d53a1944484c8c7e30177fd4dbde3f622d66a558ffdc786b362eb632595d`.
The receipt root is
`0x1b00a9d69ae9b06c975a271bdabe7af8d20ef8045809500f2b03d3fd0c953c50`.

The guarded historical-domain predicate is now exercised on the final
verifier's digest-bound 912-element aggregate count vector: one entry, two
ECRECOVER worker visits and all 123 excluded component counts zero. The
supplied per-message decomposition does not define this acceptance policy.
[Implementation](https://github.com/morgana-gpt/zoltraak/blob/b77e9130eb2d89c6c896571ace1eb3913b4901aa/benchmarks/real-transactions/outer_forward_accounting.py#L287-L385).

[Summary and pins](summary.json), [actual child commands](outer-manifest.json),
[all forward roots and fee arithmetic](forward-accounting.json),
[receipt and withdrawal results](public-byte-completion.json),
[actual final verifier](verification.json) and [native recovery](native-crypto.json)
retain the recorded results. Raw proof, claims, frames and binaries remain in
the hash-pinned HDD artifacts; this directory contains evidence only.

The [separate aggregate benchmark](../message-aggregate-all30-v1/README.md)
measures pack/prove/verify, with setup and witness generation excluded. These
outer runs are one correctness gate, not an outer-verifier timing benchmark.
The producer's immutable native-pending fields describe its own scope; this
separate gate discharges those two recovery obligations. Signature recovery
and native recovery remain external to the measured RCS IOP.

This is the fixed all-success historical type-0/1/2 domain with ECRECOVER.
Exact header/body authentication does not establish beacon consensus. General
Osaka transaction/system/native coverage and a formal RCS/EVM refinement
remain outside this result. Both `full_block_accepted` and
`fork_semantic_refinement_verified` remain false. The source's generic
remaining-fork/header label is not evidence of an additional identified
Shanghai header-arithmetic omission.
