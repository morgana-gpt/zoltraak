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

Run from the repository root on a host with the RS64 GFNI prover. Keep the
generated crates paired with this checkout. For a functional replay on a
64 GiB host, these commands limit build concurrency and disable optimization
in the two large generated witness crates. The prover and verifier retain
release optimization. Use the normal release profile for benchmarks.

```sh
export RUSTFLAGS="-C target-cpu=native"
export CARGO_BUILD_JOBS=1
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo xtask codegen evm_block
manifest=examples/evm_block/Cargo.toml
block_cargo() {
    cargo --config 'profile.release.package.zoltraak-wg1-witness.opt-level=0' \
          --config 'profile.release.package.zoltraak-wg1-witness.codegen-units=128' \
          --config 'profile.release.package.zoltraak-wg2-witness.opt-level=0' \
          --config 'profile.release.package.zoltraak-wg2-witness.codegen-units=128' "$@"
}
block_cargo test --locked --manifest-path "$manifest" --release --features proof --test block -- --test-threads=1
block_cargo build --locked --manifest-path "$manifest" --release --features proof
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

The tests also replay `blob-limit.rlp` with `blob-limit.json`. This constructed
block lands at the second blob parameter update. Four signed type 3
transactions use all 21 blobs. The parent used seven blobs and its base fee
triggers the reserve rule, raising excess blob gas from 24,000,000 to
24,305,834. The input carries the versioned hashes used by execution.

## Reproduce Ethereum mainnet block 26,709,514

This block contains one signed legacy transfer using 21,000 gas and 16
withdrawals. Its 1,317-byte RLP and pre-state witness are included for
offline replay. The witness contains the parent header, four system contract
bytecodes and 90 distinct trie nodes covering seven accounts and eleven
storage slots. The fixture was assembled from the public block, parent
header, `eth_getProof` and `eth_getCode`. Ethereum execution-specs and a
separate trie update reproduced the child state root.

With the same executable and data directory as above, run

```sh
parent=0x14b2a08dbe0bb58a485df8214987f17509aa41d5ac1bfa26bbb1e2ca565587ca
child=0x86adbd05a6b25c34f47d07b0c7712b4c7d89a01da0f019fd02505ae700a9fc4f
out=$(mktemp -d)
"$exe" prove "$parent" "$child" "$data/26709514.rlp" "$data/26709514.json" "$out/block.json"
"$exe" verify "$parent" "$child" "$out/block.json"
```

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

A query that diverges inside a supplied extension can leave its hashed
branch unopened. The [paired walk](evm-state.md#extension-endpoints) preserves
the child reference while checking the compressed path on both sides.
A query into that branch still needs its body. Deletion may also require
a sibling head to establish its node kind and path.

## Rust interface

Decode the JSON with `evm_block::decode_witness` and the raw block with
`Input::from_rlp`. Build a `Key` once and reuse it across blocks. Pass the
hash pair, input and a positive worker count to `Key::prove`. Serialize the
returned `BlockProof` with Serde. The verifier needs only its own key, the
two expected hashes and this object. `Key::verify` checks the proof including
the execution counts and packing layout. `execute` alone produces a diagnostic
witness and cannot certify a block.
