This isolated crate prepares internal witness-generation advice for the real
Ethproofs mainnet block 26,235,159 (532 transactions, 57,734,946 gas). It is
source-only and uncompiled at this checkpoint. It does not change the old
Shanghai tool, any original RCS source/key, or the proof backend. Native replay
time is outside the requested proof-only padding/scaling measurements.

The required inputs are the exact signed-block candidate and independently
authenticated parent-state fact file. Their byte pins are respectively
`744a9b4ab4c6967e366fc72e8105ec77ff5382890e91b48578d00a144b68e276` and
`264a499765dbd75b05d4cec0f5e9e60734413d077a2e2d8d26c3287ee6661ffb`.
The candidate's opaque trailing publisher metadata and supplied signer hints
are not execution authority. Original signed envelopes are decoded, matched
to the canonical block body, and recovered with checked upstream recovery.

The optional final two CLI arguments supply a supplemental ancestor JSON and
its explicit SHA256. The actual recorded 256-header input is
`/home/codex/work/evm-message-proof-artifacts/real-transactions/ethproofs-ancestor-headers-v1/ancestor-headers.json`,
SHA256 `2db1115fbfa9f6045acb3ebf93b0092187648326355380de3ff5de323ad6b79a`.
Every header is canonically decoded and hashed; labels, the valid BLOCKHASH
window, and the complete supplied chain back from the actual target parent
are checked. This authenticates linked header bytes, not consensus.

The source route reuses upstream `EthBlockExecutor`: pre-execution 2935/4788
calls, normal transaction execution, post-execution deposit/withdrawal/
consolidation requests, and withdrawals. The actual mainnet fork and BPO blob
schedule come from Reth `MAINNET`, not `BlobParams::osaka()` guessed in the
adapter. Reth header/parent/pre-execution validators and Alloy receipt/request
commitment calculations are reference comparisons, not RCS acceptance.

Version and feature provenance:

| Package | Exact source | Explicit features |
|---|---|---|
| revm | 38.0.0 | std, portable, secp256k1, c-kzg, blst, serde; defaults disabled |
| alloy-evm | 0.33.3 | default std |
| alloy-consensus | 2.0.0 | default std, k256, serde |
| alloy-eips | 2.0.0 | default std, serde, sha2 |
| alloy-primitives | 1.6.0 | default features, serde |
| alloy-hardforks | 0.4.7 | defaults |
| alloy-rlp | 0.3.15 | defaults |
| reth-chainspec, reth-consensus, reth-ethereum-consensus | v2.1.0, lock revision d58c6e3d0723a28f655e89da83c3738e47dcc364 | defaults |
| reth-primitives-traits | 0.3.2 | std; defaults disabled |

These versions are from the publisher's actual `zisk-eth-client-Cargo.lock`
under `ethproofs-input-discovery-v1`. The new lock is independently resolved
for this crate; it records registry checksums and the exact Reth commit. The
primary downloaded tarball SHA256 values match that publisher lock:

- revm38: `91202d39dbe8e8d10e9e8f2b76c30da68ecd1d25be69ba6d853ad0d03a3a398a`
- alloy-evm0.33.3: `7f092eb6af80456e4ab41c9722e777d791335bc9c00b11bc3db7bf29a432dfd0`
- alloy-consensus2: `8dbe4e5e9107bf6854e7550b666ca654ff2027eabf8153913e2e31ac4b089779`
- alloy-eips2: `afb4919fa34b268842f434bfafa9c09136ab7b1a87ce0dd40a61befa35b5408c`
- alloy-hardforks0.4.7: `83ba208044232d14d4adbfa77e57d6329f51bc1acc21f5667bb7db72d88a0831`

Relevant source was checked byte-for-byte against the registry packages:
[Alloy inspector activation](https://github.com/alloy-rs/alloy-evm/blob/f37823b018b5aff09a5c3a3cd7930534e84359ea/crates/evm/src/eth/mod.rs#L60-L85),
[block execution/commit](https://github.com/alloy-rs/alloy-evm/blob/f37823b018b5aff09a5c3a3cd7930534e84359ea/crates/evm/src/eth/block.rs#L203-L265),
[state hook sources](https://github.com/alloy-rs/alloy-evm/blob/f37823b018b5aff09a5c3a3cd7930534e84359ea/crates/evm/src/block/state_hook.rs#L1-L63),
[Revm inspector](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/inspector/src/inspector.rs#L18-L143),
[mainnet BPO schedule](https://github.com/paradigmxyz/reth/blob/d58c6e3d0723a28f655e89da83c3738e47dcc364/crates/chainspec/src/spec.rs#L105-L134).

Outputs are streamed per transaction: opcode/call trace, bounded resource
observations and blobs, full transaction delta, and source-labelled state
hooks. Separate files retain pre/post-system effects and final changes for a
later trie-root reconstruction. Root-call remaining gas and uncapped refund
are recorded separately from upstream `ResultGas` (which includes Osaka's
floor accounting). No post-prelude P/Q claims are invented from those fields.
Per-transaction initial resource snapshots are refreshed from the actual
strict DB after preceding execution, including pre-block changes.

All hooks are observational: they never return a replacement call outcome or
modify interpreter, journal, warmth, gas or execution results. Shared-buffer
calldata is copied at call start only after checking availability and length.
Account/slot warmth and storage original values account for Revm's transaction
IDs. Missing account, storage, code or requested BLOCKHASH remains an error;
zero is allowed only for authenticated absence/empty storage or actual freshly
cleared state. The supplied two missing initial code blobs are not replaced.

`trace_complete` and `resource_capture_complete` distinguish bounded complete
capture from a retained partial trace. CREATE/SELFDESTRUCT and newer opcode/
native activity are explicit frontend frontiers, not silently skipped. Current
resource advice deliberately remains incomplete after an unsupported family.
System-call state effects are retained; this initial adapter does not claim
system-call opcode traces. Successful native replay or header comparisons do
not establish saved RCS witness completeness, final state-root reconstruction,
RCS proof verification, consensus attestation or full-block acceptance.

No build, cargo check, replay, test or proof was run for this source checkpoint.
The next authorized gate must first compile this isolated crate and then run
the exact actual input under the root-coordinated resource limit. Any API or
missing-provider failure must be reported as a frontier rather than filled in.

Dependency metadata resolution alone completed successfully (attached session
31946, exited0/reaped): 404 dependencies (405 entries including this crate), lock SHA256
`af83475fdb3042e1e8a61c0bb7b47dbf3a0429bb25bd18a484752b313485dcd1`.
The publisher lock SHA256 is
`7c5af082b25121dfa181601be4302cbe0031bbbb0471b15ce6359b934d90724c`.
As in the publisher graph, `alloy-eips1.8.3` occurs under Revm's database
dependency and `alloy-eips2.0.0` serves this executor; consensus/primitives/revm
each have one selected version. No dependency compilation was performed.

The delta schema retains the historical address-keyed `accounts` object and
slot32-keyed `storage_changes` object, including zero writes and reset/delete
flags. Logs are explicitly flattened to `{address,topics,data}`. Envelope
outputs retain raw signed bytes plus gas, fee caps, actual effective price,
input, access list, authorization list and versioned blob hashes. The actual
block-env blob base fee is recorded. `ResultGas` components, calldata floor,
and root uncapped refund/unused gas are separate; no old Shanghai fee inversion
is used to fabricate modern cuts.

`source_candidate_sha256` names the Reth candidate bytes, not an RPC bundle.
`canonical_rpc_view_sha256` is explicitly unassigned. The original pinned
candidate's `execution_witness.state` remains the node-preimage source; the
scalar authenticated-prestate file alone is not a trie-proof bundle.

Root journal stages are neutral-labelled candidate facts with full loaded
account/code/storage records and actual transaction-ID-aware warmth, preloaded
precompile/access-list/coinbase sets. Their ordering was checked against the
exact upstream sources:
[pre-execution before inspected execution; fees afterward](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/inspector/src/handler.rs#L58-L74),
[root target/delegation loading](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/handler/src/execution.rs#L12-L47),
[call hook before frame initialization](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/inspector/src/traits.rs#L99-L139),
[value transfer inside frame initialization](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/handler/src/frame.rs#L176-L193),
[commit/revert before call-end hook](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/handler/src/frame.rs#L409-L429).
Thus the pre-call stage includes nonce/prepayment/authorization and target
loading before root value transfer; the post-result stage sees checkpoint
commit/revert before last-frame gas processing and transaction fee settlement.
The initialized-root stage separately retains the first-opcode facts. No P/Q
root is asserted without later candidate trie reconstruction and actual RCS
validation. Original context/code address remains distinct from the loaded
executing-code hash/bytes, including EIP-7702 delegation.
