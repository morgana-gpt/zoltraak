This crate is the generic internal EVM execution/advice stage of witness
generation. A block is data, not an adapter or a source-code specialization.
The active package/binary is zoltraak-evm in tools/evm; its Rust library is
zoltraak_evm. Execution is an internal library stage, and the only command is:

```text
zoltraak-evm mainnet-osaka BLOCK_INPUT_JSON INPUT_SHA256 FRESH_OUTPUT [HISTORY_JSON HISTORY_SHA256]
```

The standard BlockInput JSON has exactly these top-level fields:

| Field | Value |
|---|---|
| schema_version | integer 1 |
| raw_block_rlp | 0x-prefixed canonical signed-block RLP, including its header and body |
| execution_witness | upstream ExecutionWitness with state, codes, keys and headers arrays of 0x-prefixed bytes |

Unknown top-level fields are rejected. The signed block supplies its own
number, transaction count, hash commitments and fork context. All transaction
bytes come from that block. There are no alternate field names or redundant
header/transaction/hash inputs. An older downloaded manifest can be normalized
once as data to these three fields; execution has no source branch for it.
INPUT_SHA256 and the optional independent history byte pin are reproducibility
inputs, not execution constants. No scalar Prestate JSON, selected account list,
RPC view, external trace or expected state-delta file is an execution input.
Witness keys are not an account inventory or a source of default values.
Native advice is not a complete RCS witness or proof; the original single-tiling
Rs64 backend is unchanged.

The parent header must be present and hash-link to the actual block parent.
The optional history JSON supplies additional raw ancestor headers with its
own target identity and byte pin. Every header is canonically decoded and
hashed; the opaque LinkedHistory can only be constructed by this check and is
bound to the exact target header. Duplicate headers must agree, every supplied
number must be inside the BLOCKHASH window, and the supplied chain must link
from the actual parent.
Missing requested history is an error. Header linkage is not a consensus claim.

State lookups reuse the publisher-pinned public
[SparseState](https://github.com/paradigmxyz/stateless/blob/e5480e71a8031641ff471cad9dc482a7a14b32d5/crates/tries/src/zeth.rs#L115-L172)
from paradigmxyz/stateless at e5480e71a8031641ff471cad9dc482a7a14b32d5.
This is the existing Zeth implementation in the same pinned tries package,
not a new trie algorithm, dependency, vendor fork or input format. The default
Reth V2 converter drops a standalone divergent extension when its child branch
is not supplied, although that node already proves exclusion. Zeth retains the
literal extension and unresolved child digest: a path divergence yields proved
absence, whereas descending into an unresolved digest panics upstream.

StrictDb catches constructor/account/storage/final-update panics and converts
them to explicit errors. It never substitutes zero for an unknown digest.
Building with panic=abort is rejected so that this error boundary cannot be
silently disabled. The nonempty parent root must have an actual supplied
preimage, and the constructed root is compared to the parent header. All node
and code preimages are hash-indexed by the upstream constructor. The execution
overlay and immutable transaction-start snapshots remain separate from the
anchored parent trie. A failed final update latches a terminal database error;
execution returns immediately and no partially updated trie is reused.

The initial account cache is empty. `basic` and `storage` lazily query the
anchored trie, then retain runtime values independently of the immutable base.
Missing nodes/code/history remain errors. Zero is available only from proved
absence, authenticated empty storage, or execution that actually cleared or
created storage. Committed writes, literal zero writes, resets/deletions and
new code remain in the overlay. After pre-execution, all user transactions,
post-execution systems and withdrawals have committed, the terminal update
projects only dirty accounts and actual writes to upstream HashedPostState.
HashedStorage.wiped preserves resets/deletions/recreation, and explicit zero
writes remain deletions of storage leaves. Upstream
[calculate_state_root](https://github.com/paradigmxyz/stateless/blob/e5480e71a8031641ff471cad9dc482a7a14b32d5/crates/tries/src/zeth.rs#L174-L226)
applies those changes to the same authenticated sparse trie. It must equal the
header stateRoot before execution returns success. The expected root is never
an update input. Missing update paths and outstanding transaction snapshots
are errors; no unopened subtree is replaced by an inferred zero.

Each transaction-start Snapshot contains the immutable authenticated base plus
a copy of the current overlay/code map. Resource observers use that snapshot
for lazy original/current account and storage reads. They never interpret
absence from a cache as absence in state and never mutate journal warmth by
fetching advice. In-journal account/slot transaction IDs and preloaded access
sets determine actual warmth; no historical precompile1..9 assumption is used.

The executor is upstream Alloy EthBlockExecutor, with pre-execution2935/4788,
normal signed transactions, post-execution deposit/withdrawal/consolidation
requests, and withdrawals. The explicit mainnet-osaka profile uses upstream
Reth MAINNET fork and timestamp-selected BPO blob parameters; it rejects a
runtime fork outside that reviewed profile. It does not reinterpret older
Revm's EOF-based Osaka label. Header comparisons use upstream validators and
commitment routines, separately from RCS validation.

Exact source/dependency policy:

| Package | Version/source | Features |
|---|---|---|
| revm | 38.0.0 | std, portable, secp256k1, c-kzg, blst, serde; defaults disabled |
| alloy-evm | 0.33.3 | default std |
| alloy-consensus | 2.0.0 | default std, k256, serde |
| alloy-eips | 2.0.0 | default std, serde, sha2 |
| alloy-primitives | 1.6.0 | defaults, serde |
| alloy-hardforks | 0.4.7 | defaults |
| alloy-rlp | 0.3.15 | defaults |
| alloy-rpc-types-debug | 2.0.0 | defaults |
| reth-chainspec/consensus/ethereum-consensus/trie-common | v2.1.0, locked d58c6e3d0723a28f655e89da83c3738e47dcc364 | defaults |
| reth-primitives-traits | 0.3.2 | std; defaults disabled |
| tries | vendor snapshot of e5480e71a8031641ff471cad9dc482a7a14b32d5, read-only RLP export extension | unchanged upstream modules |

The Reth locator matches tries' publisher workspace so it resolves to one
source identity; the resolved lock records the exact commit. The source-only
locked graph contains 413 packages including this local crate, with exactly
one Reth git identity, one Revm38/state11.0.1/bytecode10.0.0 graph and one shared
Alloy primitives1.6.0. Cargo.lock SHA256 is
29f32b430aca9c4d0e8486960e2c40fc3f3f7d05e0e1622d614f8d1cce95088d.
Registry checksums and transitive versions are in Cargo.lock. The first compilation exposed incompatible RLP0.3.15/derive0.3.17 resolution.
The derive lock is corrected to publisher-pinned0.3.15; direct dependencies
are unchanged. The analogous TransactionEnvelope derive mismatch is corrected
by locking alloy-tx-macros to publisher2.0.0 rather than2.9.0. Reth
HashBuilder layout requires publisher alloy-trie0.9.5 rather than0.9.9;
this transitive correction also retains all direct dependency versions.
As in the publisher graph, the Revm database has alloy-eips1.8.3 while the
executor uses2.0.0; shared primitives and Revm resolve once.
No optional balance/gas/base-fee/EIP3607 checks are disabled.

Outputs retain per-transaction opcode/call traces, bounded resource ranges and
blobs, flat logs, full address-keyed transaction deltas and source-labelled
system state effects. Decoded envelope gas/fee/input/access/authorization/blob
fields accompany the original signed bytes. Actual ResultGas floor/refund
components are separate from root uncapped refund/remaining gas. No Shanghai
fee inversion fabricates modern P/Q cuts. `block_input_sha256` consistently
identifies the supplied standard input bytes in reports, deltas, root stages
and resource advice. Raw proof nodes remain in execution_witness.state; there
is no RPC-view identity or future-wrapper placeholder.

Root journal stages are neutral native observations with complete loaded code,
account/storage records and real warmth. Exact upstream source ordering:
[pre-execution then inspected execution then fees](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/inspector/src/handler.rs#L58-L74),
[root target/delegation load](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/handler/src/execution.rs#L12-L47),
[call hook before frame init](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/inspector/src/traits.rs#L99-L139),
[value transfer inside frame init](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/handler/src/frame.rs#L176-L193),
[commit/revert before call-end](https://github.com/bluealloy/revm/blob/d62933180e442319a93991fe4070dbeb466ef222/crates/handler/src/frame.rs#L409-L429).
Original context/code address remains distinct from actual loaded executing
code hash/bytes, including delegation. No P/Q root is accepted from a report.

Hooks are observational: they never replace outcomes or modify interpreter,
journal, warmth or gas. Shared-buffer calldata requires a checked live snapshot
at call start. Capture caps/errors and unsupported frontend paths are explicit;
full trace/resource flags are distinct from saved RCS witness completeness.
CREATE/SELFDESTRUCT/new-native activity is retained as an actual frontend
frontier, never silently skipped. System state effects are retained; system
opcode traces are not claimed. The final-root result is reported true only
after the actual upstream update and header comparison.
RCS/saved-witness/consensus/full-block acceptance flags
remain false; native execution does not establish those obligations.

The canonical tool has passed a locked optimized release build with four
Cargo jobs and target-cpu=native, using HDD target/tmp paths and an aggregate
24GiB RSS guard. The first builds exposed transitive macro/trie compatibility
mismatches; the corrected lock uses publisher alloy-rlp-derive0.3.15,
alloy-tx-macros2.0.0 and alloy-trie0.9.5. No direct dependency version changed.
The only local API correction borrows withdrawals as a slice; unused imports
were removed. No third-party source was patched.

The first default-reader execution stopped at a supplied divergent-extension
exclusion proof. The Zeth substitution is published at
[6632c0719d4436ebbc251cc9e0c961f19f3489b8](https://github.com/morgana-gpt/zoltraak/blob/6632c0719d4436ebbc251cc9e0c961f19f3489b8/tools/evm/src/db.rs#L19-L54).
Its locked release build passed, then the same unchanged canonical input
executed all 532 transactions of actual Osaka block26235159. Gas57,734,946,
blob gas1,966,080, receipt root, bloom, requests hash and the reconstructed final
state root matched the signed header. Final state root was
1cc12b9a4b5234cda8d1ac7a50656853df647a1deff1bc7dd7c2e5b4e0734d01.

This is one native execution/advice functional gate, not an RCS proof or a
benchmark. 413 resource captures were complete and 119 explicitly incomplete;
all_user_capture_complete, saved_rcs_witness_complete, rcs_proof_verified and
full_block_accepted remained false. Unsupported frontend records were retained.
Every build/execution child was waited/reaped, with no background process.

The source/binary/input and result pins are:

| Material | SHA256 |
|---|---|
| canonical input bytes | 00444b9326cb597146e99e9871f24db2319d327b9389d10996f6ddc1a372d7c7 |
| frozen executable | c1ecbc9b3cce284c5800c97eaf84013683b2af4a9996c3da932b98f41b1280cf |
| frozen runtime manifest | 0b665509e56d9b299912f5f905c86a193fdb15c56ae94a0fc3a823b0e4d7e064 |
| terminal functional manifest | 16d4fa6125a25afc2a2d15531d289dfd215ec78725f3848422332eca058fa184 |
| native report | 54850545691f74a8bc1be9cd3ad0ccc75cab8b0ef1b425a1181cae355e0bc61e |
| independent header-comparison summary | 2ccc54556fcffc10821fa3b791bfe3e3237c4789b3ebbedeef98db121d1af348 |

These identify retained data, not execution constants. Artifacts are under
/home/codex/work/evm-message-proof-artifacts/osaka-native/canonical-build-v6
and functional-block-26235159-v2. No witness/code/node blobs or binary are
copied into source control.

The library exposes the internal host-side
`execute_for_witness(MainnetOsaka, signed_block, ExecutionWitness, LinkedHistory,
output, provenance)` stage; the sole command is the thin data/pin I/O boundary.
The returned report and files are native execution/advice results, not a saved
RCS witness. Core component witness generation and RCS proof validation remain separate
work after this native validation gate.

Authenticated callback phase export

The vendored tries snapshot preserves all four original modules and both
licenses. provenance.json records every original file hash; export-rlp.patch
contains the exact read-only getter change. Only the standalone manifest
adapts workspace inheritance. The getter delegates serialization to existing
CachedTrie.rlp_nodes, rejects malformed node encodings, omits encoded bare
Digest references, and handles actual Null/empty tries explicitly. Every other
registry/git dependency record stays locked unchanged. Alloy trie0.9.5 becomes
a direct dependency solely for canonical node decoding; no new package is
introduced.

At actual root CALL/CREATE entry and completion hooks, a disposable copy of the
existing DB overlay applies the actual typed journal through the SAME commit
rules and HashedPostState projection used by the final-root gate. A cloned
upstream trie yields the before-value P and after-commit/revert pre-fee Q roots,
with authenticated account/storage values. CALL P includes the pre-execution
nonce increment. CREATE P contains the actual pre-create nonce n. The existing
CREATE component contract instead starts after the logical transaction-prelude
increment, at n+1. These boundaries are distinct: an exported callback root is
not automatically a message-claim root. This export changes no opcode or CREATE
kernel; binding the logical entry boundary remains block witness work.
Existing transaction-original/current journal fields remain.
Phase failure aborts advice generation; no missing state is substituted.
These facts remain native advice until actual component/resource closure.

There is ONE shared state-node-preimages.json pool for the whole block, seeded
from the original input and extended with hash-checked generated node RLP.
Same-hash conflicting bytes reject. Each node retains original-input provenance;
stages carry roots/typed values and a pool reference, never the original pool
again. The pool has explicit1GiB raw-byte/2million-node/3GiB file bounds and
reports actual raw bytes, serialized bytes, counts and file SHA256. It is written
by a streaming serializer. Final updated state nodes are included only after
the mandatory final-root/header equality check. External BlockInput and CLI
are unchanged; no per-block converter/schema or owner/clock endpoints are added.

The phase export compiled and passed the same 532-transaction native execution
gate, preserving outcomes, traces, state changes and final-header commitments.
All 1,064 callback roots, 3,304 account values and 5,254 storage values passed
an independent check against the shared canonical node pool. No root CREATE
transaction exercised the CREATE callback contract in that input. These gates
do not establish a complete component block witness or an RCS block proof.
