# Osaka block witness generation

This tool accepts a signed block and its authenticated state witness. A new
block requires new input data, with no block-specific source changes. The
backend is the original single tiling with Rs64; chiplet and secondary-tiling
experiments are parked.

The native execution/advice command is:

```text
zoltraak-evm mainnet-osaka BLOCK_INPUT_JSON INPUT_SHA256 FRESH_OUT [HISTORY_JSON HISTORY_SHA256]
```

The component witness command is:

```text
zoltraak-evm witness mainnet-osaka BLOCK_INPUT_JSON INPUT_SHA256 CIRCUITS_JSON CIRCUITS_SHA256 FRESH_OUT [HISTORY_JSON HISTORY_SHA256]
```

`CIRCUITS_JSON` is the standard `concreteComponentLibrary` exported from
`ZoltraakEVM/ExportCircuits.lean`. It is program configuration, shared by blocks.
The command executes the native advice stage and then feeds each transaction
to the existing component runner. It writes complete message witnesses only
when local equations, resource histories and the full typed plan close.
Unsupported paths return errors. There is no saved message plan, external
trace or selected-account file among its inputs.

After witness generation finishes, the execution benchmark command is:

```text
zoltraak-evm benchmark CIRCUITS_JSON CIRCUITS_SHA256 WG_MESSAGES_DIR FRESH_OUT THREADS
```

`THREADS` is 4 or 24. The command selects the actual backend worker pool,
checks every message and native receipt, packs the aggregate witness, proves,
and verifies the resulting proof. Source/key preparation, witness validation,
packing, proving and verification are reported separately from generation.

The component path starts with ordinary root CALL messages. Internal creation,
deletions and native scheduling are connected to their existing component
bodies; complete-message functional gates are in progress. Transaction admission/settlement and ordered
system-message proof binding are still incomplete. Neither command currently
returns a complete verified RCS block proof. Native replay is advice, not
component proof authority.

## Witness-generation coverage and unfinished paths

Witness generation is generic: block numbers, transaction indices, account
addresses and source component counts do not select implementation branches.
Every path exercised by the benchmark input must close before the benchmark
runs. Rare unused paths may remain unfinished only when explicitly listed.

| Path | Current state |
|---|---|
| Internal CREATE/CREATE2, constructor return and runtime installation | Scheduler integrated; CREATE2 with constructor SELFDESTRUCT passed a complete-message gate; other creation paths await the block run |
| SELFDESTRUCT lifecycle closure | Constructor and preexisting-contract complete-message gates passed |
| Unaligned ECRECOVER input | Complete-message gate passed with five covering input words and the canonical native check |
| SHA256, RIPEMD160, identity, MODEXP native scheduling | Engines and scheduler compiled; complete-block witness run pending, RIPEMD160 unused |
| BN254 and point-evaluation native I/O | Point-evaluation complete-message gate and native check passed; BN254 gate pending |
| Root CREATE entry | Unfinished; the logical nonce-paid entry differs from the raw callback |
| BLAKE2f, BLS and P256 native dispatch | Unfinished; unused by the current benchmark input |

The native-receipt boundary binds call bytes, gas and result to an independent
established-library check. These checks are separate from the RCS proof timing;
Keccak and wide multiplication retain their existing backend subprotocols.

The witness generator groups EXP entry, arithmetic and resume before checking
the complete RAM transition. It retains every physical component and ordered
typed recipe. The existing Keccak fault continuation likewise uses its exact
cancelling histories. Compact root metadata is independent of capped debug
records; signed input and the complete transaction result bind its byte
lengths and hashes. A missing transient key in the current generation invokes
the explicit final-state lookup and extends the existing auxiliary declaration
group using a genuinely emitted initial row. Other missing KV/warmth data
remains an error. Complete typed replay and global closure are still required.

## Block input

The JSON has exactly three top-level fields; unknown fields are rejected.

| Field | Value |
|---|---|
| `schema_version` | `1` |
| `raw_block_rlp` | Canonical signed-block RLP as `0x`-prefixed bytes |
| `execution_witness` | Upstream `ExecutionWitness`: state nodes, code, keys and raw ancestor headers |

The block supplies its header, signed transactions and fork context. SHA256
arguments pin input bytes for reproducibility; they are not execution
constants. The parent header must hash-link to the block. Optional history
adds raw ancestors with an independent byte pin; every supplied header must
link into the actual parent chain within the BLOCKHASH window.

State and code come from the witness and executed writes. Witness keys are
not an account inventory. Missing requested nodes, code or history are errors.
Zero comes only from authenticated exclusion, empty storage or an explicit
execution/transaction rule.

## State and message boundaries

The native stage uses pinned Alloy `EthBlockExecutor`, Revm Osaka and Reth
mainnet rules, including timestamp-selected blob parameters, transaction
signatures, system effects, withdrawals and receipt/header comparisons.
Account and storage openings reuse the pinned upstream
[SparseState](https://github.com/paradigmxyz/stateless/blob/e5480e71a8031641ff471cad9dc482a7a14b32d5/crates/tries/src/zeth.rs#L115-L172).
The local vendor copy adds read-only RLP preimage export and an immutable
`ValidatedNodeIndex`. Its public constructors check digest labels and canonical
node RLP; P/Q views share the same `Arc` index through the existing upstream
prehashed-trie constructor. They do not rebuild, copy or rehash the node pool.
The legacy raw-witness constructor still validates its input. Trie failures are
errors; unresolved hashes never become zero values. Panic-abort builds are
rejected because they would bypass that upstream error boundary.

A shared, hash-checked node pool retains original and generated trie preimages.
Actual root CALL callbacks expose state before value transfer and after
commit/revert, before fee settlement. Raw root CREATE callbacks precede its
nonce update and do not equal the existing logical nonce-paid message entry;
that boundary must be bound explicitly. Source semantics are unchanged.

Component resource IDs and clocks come from the component allocator and
execution, independently of native trace IDs. Account/slot advice is checked
by actual trie components. ECRECOVER input is read from current component RAM;
its public receipt is independently checked with the established precompile
library. A debug capture limit is not a substitute for witness completeness.

## Current verification

The locked optimized tool build passes with the component backend enabled.
All 413 prior native package identities/versions remain; the linked graph has
468 packages. Exact versions/checksums are in `Cargo.lock`. Heavy jobs use
four workers, HDD build/temp paths and a 24 GiB aggregate memory bound.

The canonical input for Osaka block 26,235,159 has executed all 532 transactions
natively: gas 57,734,946, receipts, bloom, requests and reconstructed final state
root match the header. All 1,064 captured callback roots were independently
checked against the shared node pool. The final state root is
`1cc12b9a4b5234cda8d1ac7a50656853df647a1deff1bc7dd7c2e5b4e0734d01`.
These are native functional results. The current run finishes component
witnesses for the block's user transactions and benchmarks their aggregated
Rs64 execution proof at four and 24 threads. Witness-generation time is
reported separately. Independent fee/header/system proof binding and complete
block acceptance remain outside that benchmark.
