Public execution inputs are available for actual Ethproofs block **26,235,159**:
57,734,946 gas used, gas limit 59,941,408, 532 transactions. Its canonical
21-field header hashes to
`0xef2d2364841157023002e46411735a80b93c21c68aaf3f5f45118d4aa6ce3ef3`.
The public Ethproofs frontend reports seven proved records for this exact
block, including ZisK proof 26,569,032. These are reported records; no foreign
proof binary was downloaded or verified. The current repository input bytes
are not established as the exact private bytes used for that earlier proof.
The metadata route is the site's published
[frontend block handler](https://github.com/ethproofs/ethproofs/blob/b0543ef9a6042af51506b25b2153334a21eeadc6/app/api/blocks/%5BblockId%5D/route.ts#L1-L33).

The pinned source is `0xPolygonHermez/zisk-eth-client` commit
`dfa27ff2e3544fb3c7467499415830d20de2218d`. Two actual input files were
downloaded, **24,114,504 bytes combined**, below the initial 64 MiB cap.
Repository license files are MIT and Apache-2.0. Full URLs, Git blob IDs,
SHA256 hashes, metadata responses and executed decoder hashes are recorded
in `provenance.json`; large binaries, nodes, code and candidate JSON stay on
HDD under `real-transactions/ethproofs-input-discovery-v1`.

| Input | Bytes | SHA256 |
| --- | ---: | --- |
| Reth | 12,295,120 | `8469643b31ccd59bb5d85583561344410dd92d1d79d7028b1de195c424679602` |
| Ziskethone | 11,819,384 | `fdcd80387312861ae17997f8852f46c7e26217a28ba3d0c4aaf3044510a9f09c` |

The Reth file has two length-prefixed ZiskStdin frames. Its public frame
starts with a bincode-2 standard-length-prefixed **canonical whole-block
RLP**, preserving the exact signed transaction envelopes and withdrawals.
The remaining public chain configuration/recovered-key bytes are retained
opaquely and confer no signature authority. Its second frame contains the
four exact ExecutionWitness vectors: state-node preimages, code images,
plaintext key preimages and RLP ancestor headers. Complete frame consumption,
canonical RLP, header hash and parent linkage were checked.
The exact sources specify the
[two frames](https://github.com/0xPolygonHermez/zisk-eth-client/blob/dfa27ff2e3544fb3c7467499415830d20de2218d/crates/clients/reth/input/src/lib.rs#L68-L85),
[whole-block RLP adapter](https://github.com/0xPolygonHermez/zisk-eth-client/blob/dfa27ff2e3544fb3c7467499415830d20de2218d/crates/clients/reth/guest/src/lib.rs#L89-L122), and
[ExecutionWitness fields](https://github.com/alloy-rs/alloy/blob/92906e3f12454cba2a2edf0a9698aefbb9e09cd2/crates/rpc-types-debug/src/execution_witness.rs#L6-L60).

| Decoded Reth data | Count |
| --- | ---: |
| Transactions | 532: 60 legacy, 463 type 2, 6 type 3, 3 type 4 |
| Withdrawals | 16 |
| Raw trie-node preimages | 20,658 |
| Code images | 516 |
| Plaintext key entries | 1,124 address entries + 2,581 slot entries |
| Ancestor headers | 1: parent 26,235,158 |

The matching Ziskethone file is one framed ZEG0 v13 stream, with exact
format source pinned through submodule
`fdb6cbbd88cb24c688c7602e5a01e64e18736c68`. It explicitly labels the trie
leaves by account and per-account storage slot. All 532 signed envelopes
are byte-identical between formats; their code-image multisets also match.
Its 1,180 account rows and 3,647 contextual storage rows include every Reth
plaintext key and additional absent/sibling keys. Slot key entries are not
distinct slots: Reth has 1,901 distinct slot preimages, versus 2,862 in ZEG0.
ZEG0 adds 56 addresses and 961 distinct slots. An initial mistaken equality
check and its failure are preserved; the formats are not relabeled equal.
The pinned format explicitly documents its additional
[authenticated empty leaves](https://github.com/0xPolygonHermez/ziskethone/blob/fdb6cbbd88cb24c688c7602e5a01e64e18736c68/BINARY_FORMAT.md#L320-L329).

The bounded Python input audit checked all 20,658 node preimages and then
authenticated **all 1,180 labelled account paths** against the parent state
root: 1,124 exist and 56 are proved absent. All 3,647 labelled storage values
match their actual account storage-root lookups, including authenticated
absence. Transaction and withdrawal indexed trie roots match the target
header. The resulting authenticated prestate JSON is 10,225,092 bytes,
SHA256 `264a499765dbd75b05d4cec0f5e9e60734413d077a2e2d8d26c3287ee6661ffb`.
It carries actual values and byte images, with no circuit handles or clocks.

All 242 distinct direct transaction targets have their nonempty initial
code available. Two other witnessed accounts have code hashes whose bytes
are absent from the supplied image vector; they are listed in the report.
Two bounded public `eth_getCode` reads at the exact parent block returned
HTTP 403, and stopped. There was no auth/header retry or empty-code default.
A later offline executor must still error on any unavailable requested code
or historical hash. Both files contain only one parent header, even though
the generator's documented default can request more ancestors.

A separate public acquisition subsequently supplied all **256 ancestor
headers**, for blocks 26,234,903 through 26,235,158. Each canonical header hash
and parent link was checked back from the selected target's parent hash. The
supplemental file is 394,143 bytes, SHA256
`2db1115fbfa9f6045acb3ebf93b0092187648326355380de3ff5de323ad6b79a`.
The [acquisition source](../fetch_ancestor_headers.py) preserves bounded raw
RPC responses; `ancestor-header-report.json` records the actual file size,
source hashes and completed process. The original publisher inputs remain
unchanged. This is header data authentication, not consensus or execution.

This is an actual usable, pinned larger-block input route, with scoped input
checks. It is **not** a block execution, signature check, local/foreign proof
verification, fork-semantic refinement, occupancy measurement or throughput
benchmark. Type-3/type-4 handling, system transitions, all actual code/native
accesses, receipts and final-state execution still need the real frontend.
The ZEG0 input declares fork ID 7 (Osaka); that declaration is not a semantic
compatibility proof. The parent consensus anchor remains external trust.

The three published Python copies use `--artifacts DIR` and repository-relative
existing helpers. The executed staging-source hashes and this narrow path
selection difference are itemized in provenance. For a fresh HDD directory
holding the two hash-pinned input binaries:

```sh
python3 decode_reth.py --artifacts "$HDD"
python3 decode_zeg.py --artifacts "$HDD"
python3 authenticate_prestate.py --artifacts "$HDD"
```

The newer suggested blocks 26,660,947 and 26,660,958 had no matching input
file in the four complete repository trees inspected. RSP/Pico document
local/RPC fetching, not a matching published object in those inspected
trees/releases. This is a bounded search result, not a global absence claim.
