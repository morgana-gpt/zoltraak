# BE Keccak word-interface validation

The separate BE Keccak specialization passes its actual protocol gate. The
gate verifies the native Keccak GKR, all exposed word endpoints, the public
word-affine map, both tilings and the global WHIR commitment/opening. It does
not yet implement or validate the EVM SHA3 caller or sponge absorption.

The [design review](https://github.com/morgana-gpt/zoltraak/blob/c1a65360fb9af3d3f509038331b57470cbf87ca2/IRs/Word-DSL-keccak-big-endian-review.md#L1-L185)
explains why the BE boundary removes byte-swap constraints without changing
the global map to a bit-affine map. Byte reversal belongs inside the keyed
Keccak protocol, before its terminal word functionals leave the chiplet.

## Implemented boundary

`keccakFBE` takes 25 BE input lane words and produces 25 BE output lane
words. The compiler adds 25 hidden BE midpoint words. A standalone source with 25 declared input words has
75 primary words. Each invocation allocates 50 output/midpoint words and
exposes 75 images; affine input views allocate no additional words. There
is no extra Boolean chiplet invocation. Lane
order remains x + 5y; only the eight bytes within each word are reversed.
The [operation and result shape](https://github.com/morgana-gpt/zoltraak/blob/1ae1ede48ad724bcbb4b5ddab254c33ecbcf33a7/ZoltraakEVM/ZkEvm/WordDsl.lean#L93-L100)
are explicit, and the [compiler constructs the 75 ports](https://github.com/morgana-gpt/zoltraak/blob/1ae1ede48ad724bcbb4b5ddab254c33ecbcf33a7/src/dsl/word.rs#L1044-L1047)
as input, midpoint and output.

The [public word-order convention](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/verifier/src/keccak.rs#L53-L79)
uses native bit π(z) = z XOR 56 for exposed bit z. Native rounds retain the
ordinary LE Keccak convention. The protocol changes the first packing basis,
the [midpoint word-opening pivot](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/verifier/src/keccak.rs#L326-L338)
and the [terminal input-slice ordering](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/verifier/src/keccak.rs#L340-L362).
The donor [reorders native state rows, while preserving raw spare rows](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/keccak_gkr/src/open.rs#L370-L394).
The adapter also uses BE zero-instance midpoint/output corrections.

Arithmetic specialization 18 is [registered only when a source contains a BE
invocation](https://github.com/morgana-gpt/zoltraak/blob/ebb8aa61f044a6e788d0115992008e4eb34afa61/src/word_chiplets/protocol.rs#L311-L328).
This is distinct from the reserved resource channels 117 and 118. LE family
17, LE cursor 33 and hash request/completion channels 32/34 keep their
existing meanings. There is no witness-selected word-order flag.

## Complete proof gate

The gate uses the published wiring source
`ebb8aa61f044a6e788d0115992008e4eb34afa61`, donor/verifier/PCS fork
`202fbd13a6e521e406ddf449320ca935b72e2cd5`, and the published control driver
`5ea1337b25660d22a7f6aa9c459d0a13917d6014`. All 92 frozen library hashes
were checked before compiling the small drivers. Native and Rayon worker
counts were both four, using the System allocator.

| Gate | Result |
| --- | --- |
| BE, mixed LE/BE and LE cross-key companion | 15 complete proofs accepted |
| BE false relations or substituted call receipt | 11 generated complete proofs rejected |
| BE malformed or trailing proof bytes | 15 rejections |
| BE proof under LE key, and converse | Both rejected |
| Independent native output/basis cases | 1,601 passed |
| Changed raw input/midpoint/output ports | All 75 rejected by the native diagnostic |
| Unchanged LE callable | 3 complete proofs accepted; 3 generated false proofs rejected |
| Unchanged permutation side 17 | 6 complete proofs accepted |
| Retained LE and side-17 valid/false streams | All 12 byte-identical |

The BE cases include live counts 0, 1, 3, 511, 512 and 513, covering the
512-instance packing threshold and zero-instance padding corrections. They
exercise dense, factored, staged, native-bypass and fused transport modes.
The [driver enumerates the exact cases](https://github.com/morgana-gpt/zoltraak/blob/5ea1337b25660d22a7f6aa9c459d0a13917d6014/benchmarks/word-chiplets/keccak_be_check.rs#L209-L245).
A mixed batch proves three LE and one BE invocation in one word session.
The actual Lean-exported control source has 50 source-trace words and 25
unnamed midpoint words. A [different locally valid permutation still fails
the original public call receipt](https://github.com/morgana-gpt/zoltraak/blob/5ea1337b25660d22a7f6aa9c459d0a13917d6014/benchmarks/word-chiplets/keccak_be_check.rs#L350-L372).

The BE batch ceiling rejects before donor allocation. A program containing
no BE invocation can still use unrelated permutation side 18 above that
Keccak ceiling. No capacity restriction was added to that old namespace.

## Dependency and evidence boundary

The actual Cargo graph has one fork donor, one fork PCS and one fork
verifier. The original shared primitive, parallel and Fiat-Shamir packages
remain at `14dd27313b57f291d5480d2b0fdfbb2c55f55314`.
The [donor manifest pins those identities explicitly](https://github.com/morgana-gpt/leanVM/blob/202fbd13a6e521e406ddf449320ca935b72e2cd5/crates/experimental_prover/keccak_gkr/Cargo.toml#L10-L19).
The pre-existing PCS change is preserved. The verifier-only consumer also
builds, and the fresh 69-module Lean export preserves all 350 old source
records exactly.

The machine-readable record is
[keccak-be-validation.json](../benchmarks/word-chiplets/keccak-be-validation.json).
It records complete proof hashes, source revisions, runtime/log manifest
hashes, replay commands and exact retained-stream comparisons. Frozen build
artifacts remain in `keccak-be-integration-v1`; proof artifacts and logs
remain in `keccak-be-gate-v1` under the shared artifact directory. No build
artifacts or proof binaries are committed.

These are correctness and preservation gates, with no timing claim. The
separate BE and LE dense families retain the documented batch-padding
tradeoff. Actual caller absorption, Ethereum padding, paid RAM reads,
resource channels 117/118 and digest consumption still require the next
connected EVM proof.

## Consumer and old-catalogue compatibility

The [consumer validation](../benchmarks/word-chiplets/keccak-be-consumer-validation.json)
checks the actual optimized producer build and verifier-only consumer. Its
package graph has one fork donor, PCS and verifier and one original shared
field/thread/transcript package each. All 69 word-DSL modules compile afresh;
the exported 350 old sources are identical. Their complete physical layouts
and component-image matrices also match the previous frozen compiler exactly.
These are compatibility checks, distinct from the complete proof gate above.
