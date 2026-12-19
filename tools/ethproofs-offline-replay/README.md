This crate is the generic internal EVM execution/advice stage of witness
generation. A block is data, not an adapter or a source-code specialization.
The canonical integration location is tools/evm: one generic EVM entrypoint,
with execution as an internal library. The root will transplant/rename this
isolated source during cleanup; this branch does not move shared paths or add
another public adapter. Native advice is not RCS proof authority. The original
single-tiling/Rs64 backend is unchanged.

The CLI is:

```text
mainnet-osaka INPUT_JSON INPUT_SHA256 FRESH_OUTPUT [HISTORY_JSON HISTORY_SHA256]
```

`INPUT_SHA256` and the optional independent history byte pin are reproducibility
inputs, not hardcoded execution policy. The input object has schema_version1,
raw_block_rlp, and the standard ExecutionWitness object containing state node
preimages, code bytes and ancestor headers. Witness keys are not an account
inventory or a source of default values. Optional redundant block_hash,
raw_header_rlp and raw_signed_transactions fields are checked against the signed
block; they are not required to execute it. No block number, transaction count,
block hash or selected input SHA is fixed in the execution logic. No scalar
Prestate fact JSON or prepopulated per-block account list is required.

The parent header must be present and hash-link to the actual block parent.
The optional history JSON supplies additional raw ancestor headers with its
own target identity and byte pin. Every header is canonically decoded and
hashed; the opaque LinkedHistory can only be constructed by this check and is
bound to the exact target header. Duplicate headers must agree, every supplied
number must be inside the BLOCKHASH window, and the supplied chain must link
from the actual parent.
Missing requested history is an error. Header linkage is not a consensus claim.

State lookups reuse the publisher-pinned public
[StatelessSparseTrie](https://github.com/paradigmxyz/stateless/blob/e5480e71a8031641ff471cad9dc482a7a14b32d5/crates/tries/src/default.rs#L25-L104)
from paradigmxyz/stateless at e5480e71a8031641ff471cad9dc482a7a14b32d5.
Construction reveals/authenticates the supplied sparse node forest against the
actual parent stateRoot. Account/storage queries distinguish proved absence
from an incomplete witness. This crate introduces no new trie traversal or
proof algorithm. The upstream WitnessDatabase wrapper is crate-private; the
existing local StrictDb therefore wraps the public reader with its own runtime
commit overlay and code/history maps.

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
[calculate_state_root](https://github.com/paradigmxyz/stateless/blob/e5480e71a8031641ff471cad9dc482a7a14b32d5/crates/tries/src/default.rs#L279-L342)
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
| tries | git e5480e71a8031641ff471cad9dc482a7a14b32d5 | upstream defaults |

The Reth locator matches tries' publisher workspace so it resolves to one
source identity; the resolved lock records the exact commit. The source-only
metadata gate resolved 416 packages including this local crate, with exactly
one Reth git identity, one Revm38/state11.0.1/bytecode10.0.0 graph and one shared
Alloy primitives1.6.0. Cargo.lock SHA256 is
34be9857c07c581fc91dcfd744e1300208794aef08171e5b9e444020195054a2.
Registry checksums and transitive versions are in Cargo.lock. No previously
locked registry package/version/checksum was removed by this resolution.
As in the publisher graph, the Revm database has alloy-eips1.8.3 while the
executor uses2.0.0; shared primitives and Revm resolve once.
No optional balance/gas/base-fee/EIP3607 checks
are disabled by this adapter.

Outputs retain per-transaction opcode/call traces, bounded resource ranges and
blobs, flat logs, full address-keyed transaction deltas and source-labelled
system state effects. Decoded envelope gas/fee/input/access/authorization/blob
fields accompany the original signed bytes. Actual ResultGas floor/refund
components are separate from root uncapped refund/remaining gas. No Shanghai
fee inversion fabricates modern P/Q cuts. `source_candidate_sha256` is an input
byte identity, not an RPC bundle hash; canonical RPC-view identity remains
unassigned until an actual common data view is produced. Raw proof nodes remain
in the original input's execution_witness.state.

Root journal stages are neutral candidate facts with complete loaded code,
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

This generic refactor is source/dependency-only and uncompiled. No build,
cargo check, replay, tests or proof was run for it. The library exposes the
internal host-side
`execute_for_witness(MainnetOsaka, signed_block, ExecutionWitness, LinkedHistory,
output, provenance)` stage; the sole existing command is a thin data/pin I/O
boundary. No block/count/input SHA is an execution constant. The returned
report and output files are native execution/advice results, not a saved RCS
witness. The next validation is root-coordinated compilation and actual
execution; no successful execution result is claimed by this source leaf.
