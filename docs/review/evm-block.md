# Proving one stateless Osaka execution block

A verifier supplies two independently obtained hashes in conventional hex order.
The parent must already be accepted. The child identifies the proposed execution
header. The proof binds both hashes and exactly one execution of the block entry
point. The verifier reconstructs this statement with its own program key.

The program fixes Ethereum chain ID 1 and Osaka rules. The child timestamp
selects the mainnet blob schedule.

| First timestamp | Target blobs | Maximum blobs |
| --- | ---: | ---: |
| 1764798551 | 6 | 9 |
| 1765290071 | 10 | 15 |
| 1767747671 | 14 | 21 |

The caller selects the fork and supplies the consensus context. This includes
checking the proposed header against the intended beacon block, withdrawals
and execution requests. Fork choice, consensus signatures, blob sidecar
availability and later fork rules are outside this execution proof.

## Reproduce the request block

Run from the repository root on a host with the RS64 GFNI prover. Code
generation compiles two large Rust crates. Use one build job to limit peak
memory on smaller builders. Keep the generated crates paired with this checkout.

```sh
export RUSTFLAGS="-C target-cpu=native"
export CARGO_BUILD_JOBS=1
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo xtask codegen evm_block
manifest=examples/evm_block/Cargo.toml
cargo test --locked --manifest-path "$manifest" --release --features proof --test block -- --test-threads=1
cargo build --locked --manifest-path "$manifest" --release --features proof
```

The following commands use a fresh output directory. The prover verifies
its own proof before writing it and refuses to replace an existing file.

```sh
exe="$CARGO_TARGET_DIR/release/evm-block"
data=examples/evm_block/tests/data
parent=0x66addafd2a96c824dee60b8077b57846097c8a308097527ce06981e8366b0209
child=0x3695648739c4d3b10d37c5237cafcae2383758ece566939c85800f60814d8295
out=$(mktemp -d)
"$exe" prove "$parent" "$child" "$data/requests.rlp" "$data/requests.json" "$out/block.json"
"$exe" verify "$parent" "$child" "$out/block.json"
```

The fixture uses three signed EIP-2930 transactions. The first two enqueue
requests through the standard withdrawal and consolidation predeploys.
The third calls a test contract that emits a deposit event. Ethereum
execution-specs Osaka at revision `a7c0f8f66608c9c4d0f0a77a03abfdb3754adb58`
computed and checked the header. Gas used is 330006. The three request streams,
including their type bytes, contain 193, 77 and 117 bytes in consensus order.
This is a constructed test block.

## Prover inputs

The block file contains the RLP list of header, transaction list, empty
ommer list and withdrawal list. Legacy envelopes are lists. Each typed
envelope is wrapped as one RLP byte string. Blob transactions carry the
versioned hashes used by execution.

The witness file is a JSON object with three arrays of hex byte strings.

| Key | Data |
| --- | --- |
| `headers` | Contiguous RLP ancestor headers in increasing height order, ending with the parent. Include 1 through 256 headers, covering all BLOCKHASH reads. |
| `state` | RLP node preimages for the union of accessed pre-state accounts and storage slots. Include absence paths and sibling heads needed when deleting keys. |
| `codes` | Pre-state bytecode preimages. Each bytecode can be supplied once, in any order. |

WG1 loads pre-state keys on demand. Newly deployed bytecode and delegation
designators remain available within the block. Reverting changes which
code hash is live. The paired state walk authenticates the parent and final
roots in one pass. The circuit recomputes transactions, cumulative gas,
blob gas, receipts, logs bloom, withdrawals and requests. The prover
does not need intermediate roots or receipts.

**Sparse witness limitation.** If a missing key diverges inside an extension
node, the current paired walk may need the referenced branch body as well.
Some minimal proofs omit it. A missing preimage stops witness generation.

## Rust interface

Decode the JSON with `evm_block::decode_witness` and the raw block with
`Input::from_rlp`. Build a `Key` once and reuse it across blocks. Pass the
hash pair, input and a positive worker count to `Key::prove`. Serialize the
returned `BlockProof` with Serde. The verifier needs only its own key, the
two expected hashes and this object. `Key::verify` checks the proof including
the execution counts and packing layout. `execute` alone produces a diagnostic
witness and cannot certify a block.
