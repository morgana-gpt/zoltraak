# Type-2 signing preimage and hash binding

Source-only proposal, 18 December 2026. Base: published c0fbc098702865fff85535ca544471ce74d128e6. No implementation, build, proof, benchmark or signature-validity result is included. The recommended implementation boundary is one prefix-first source plus a header/scalar wrapper; the existing BE permutation and later sponge blocks remain unchanged.

## Exact bytes and available spans

The signing digest is Keccak-256(0x02 || RLP([chain, nonce, priority, maxFee, gas, to, value, data, accessList])). The signed envelope additionally contains parity/r/s. See [EIP-1559](https://eips.ethereum.org/EIPS/eip-1559#specification) and the pinned [Osaka signing_hash_1559](https://github.com/ethereum/execution-specs/blob/10b6ce9c664e44099bca63387faf88504fa68e1f/src/ethereum/forks/osaka/transactions.py#L828-L852). The complete signed transaction's hash is a separate value.

The current [Type2Header return ABI](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/Type2Header.lean#L15-L38) is 26 words: next clock, twelve payload-start/payload-length pairs, and creation flag. The parser authenticates type 2, exactly twelve ordered fields, and outer-list exhaustion through [thirteen actual header calls](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/Type2Header.lean#L49-L78). Payload spans omit item headers.

For original immutable bytes E of length N, define S = outer.payloadStart, U = access.payloadStart + access.payloadLength = access.itemEnd, L = U − S, and B = E[S:U]. B includes the encoded headers of all nine fields, including the access-list header and children.

U is derivable from current returns; S is not returned. Keep the existing ABI unchanged initially: after the header call, make one additional rlp_item_header(owner, N, 1, N, clock) call, require isList = 1 and itemEnd = N, and use its authenticated payloadStart as S. Its [five returned coordinates](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/RlpHeader.lean#L25-L51) and [checked endpoint/callable](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/RlpHeader.lean#L194-L220) already support this bounded two-cell read. A later separate header-view callable can expose S without rereading; do not silently change existing arities. Derive U/L with checked integer operations and require S ≤ U ≤ N.

## Prefix replacement avoids a payload copy

Construct canonical list header H(L):

- L ≤ 55: emit one byte 0xc0 + L.
- L ≥ 56: emit 0xf7 + k followed by the shortest k-byte big-endian L, with k in 1..8. Check the full length bound and nonzero leading length byte. For k = 8, the upper bound is the existing u64 domain.

Let P = 0x02 || H(L), h = length(P), so 2 ≤ h ≤ 10. Hash P || B; never retain the signed-list prefix, whose length includes the signature items and whose length-of-length may also differ.

The recommended first-block source reads one contiguous original view:

1. Compute A = S − h, T = U − A using checked subtraction; check T = h + L without overflow.
2. Read E[A:U], but overwrite its first h bytes with P. Every later byte is already B.
3. Normalize the first rate window at address A with the existing BE funnel. Replace the prefix through fixed-position masks and constrained slices of L. At most the first two 64-bit BE lanes change.
4. For T ≥ 136, absorb that complete block from zero state, run the existing BE permutation, then emit the existing cursor at original address A + 136 with remaining T − 136. All subsequent blocks are ordinary original input views.
5. For T < 136, mask the exact T message bytes, replace the prefix, and perform the prefixed tail's Ethereum Keccak padding. For T = 136, retain the existing extra zero-data padding permutation.

A is nonnegative for valid envelopes because canonical RLP header length is monotone and L is no larger than the signed outer payload length; the source checks it directly. Also A + T = U ≤ N. Physically read cells may contain suffix bytes after U, which must be masked out. Keep all existing active-cell/timestamp checks. There is no new immutable owner, full-message copy, second commitment, or extra permutation beyond normal Keccak padding.

Reuse/refactor the [normalization/full-block constructors](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/SpongeBE.lean#L136-L193), [tail masks/padding](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/SpongeBE.lean#L240-L279), and [exact-rate extra block](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/SpongeBE.lean#L281-L291). Only the first-block prefix source is new; the existing ordinary begin source alone cannot express replacement. Public prefix-width/alignment/full-or-tail conformations must constrain their selectors, with identical logical callable arities. No performance claim precedes measurement.

## Proposed exact interfaces and authentication

These are proposed new callable names, not implemented APIs:

| Callable | Ordered arguments | Ordered results |
| --- | --- | --- |
| type2_signing_hash | run, hash_ticket, input_owner, envelope_end, base_clock (5) | next_clock, digest[0..3], y_parity, r[0..3], s[0..3] (14) |
| keccak_be_type2_signing_view | run, hash_ticket, input_owner, envelope_end, S, L, clock (7) | next_clock, digest[0..3] (5) |
| rlp_item_header (existing) | owner, envelope_end, item_start, container_end, clock (5) | payloadStart, payloadLength, itemEnd, isList, firstPayloadByte (5) |
| input_uint256_view (existing) | owner, envelope_end, payload_start, payload_length, clock (5) | next_clock, value[0..3] (5) |

The top wrapper binds the complete type2_header_sequence receipt; obtains S through the companion outer-header receipt; decodes r and s from their bound spans using [the existing uint256 reader](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/InputUInt256.lean#L81-L144); then calls the signing-view source. y_parity equals the already returned parity.payloadLength: the header constrains that length to {0,1} and to the actual first payload byte, using empty integer encoding for zero ([constraints](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/Type2Header.lean#L79-L104)). No additional parity reader is necessary.

To claim canonical decoded access-list semantics, also consume type2_access_list(owner, N, access.payloadStart, U, clock) → (next_clock, address_count, key_count). [Its existing recursive receipts](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/Type2AccessList.lean#L129-L162) validate actual children. The header alone validates only the list header. A hash-only gate without child validation must be labelled an exact encoded nine-item hash, not valid access-list semantics. Compose the same owner/spans with the header/affordability caller to avoid substituting a second transaction.

Advance the real next clock after every parser, reader and access-list job. A full first-block signing-view conformation sends the existing cursor and consumes the actual completion to bind its returned digest/clock. A short conformation computes its digest directly. No new resource channel is needed:

- Cursor: [118, run, hash_ticket, next_absorb_clock, 2, input_owner, A + 136, T − 136, state[0..24]] — 33 words.
- Completion: [34, run, hash_ticket, completion_clock, digest[0..3], 2, input_owner] — 10 words.

These are [the existing exact interfaces](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/SpongeBE.lean#L16-L46). Digest limb order remains [BE lane3, BE lane2, BE lane1, BE lane0], matching Word256's four little-endian limbs and the usual serialized Keccak digest. Never send ordinary request 32 for E[A:U], which would hash its unmodified prefix. Require the full-case completion clock to follow the first-block clock, and retain the exact caller-owned run/ticket and owner. Completion 34 does not repeat S/L, so unique live hash-job identity is a real precondition, not a consequence of naming a witness hash_ticket. The first fixture must admit only one signing job for that (run, ticket), with no other hash client using it; composition must retain or prove the existing ticket-ownership discipline. Add a deliberate ticket-collision/substituted-completion control before claiming concurrent composition.

Use the existing BE distinguished family 18 unchanged: ports [input25, hidden round-12 midpoint25, output25]. [All 75 ports are emitted](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/dsl/word.rs#L1055-L1062), with [existing midpoint generation](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/dsl/word.rs#L701-L714) and [BE convention](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/word_chiplets/keccak_state.rs#L52-L67). Retain the current [local batch resource limit](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/word_chiplets/keccak_be.rs#L14-L31). No ECDSA circuit or cryptographic primitive is added.

The public boundary closes only admitted original input facts/demand and the actual top-level signing call/result. All parser, scalar, cursor and completion receipts are produced/consumed internally; none is private external authority. Existing [input facts](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/ImmutableInputDeclarations.lean#L13-L23) and [call/resource domains with exact arity](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/src/dsl/word/link.rs#L1-L30) remain authoritative. New sources/callable names enter the key normally; existing protocol formats stay unchanged.

## Retained-vector example and first gates

[The pinned fixture offsets](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/benchmarks/word-chiplets/rlp-header-replay/make-fixtures.py#L72-L82) give N = 964, S = 4, U = 897. Therefore L = 893 = 0x037d, P = 02 f9 03 7d, h = 4, A = 0. The correct preimage is that P followed by E[4:897], totalling 897 bytes. E[:897] instead starts 02 f9 03 c0 and is incorrect. This review has not computed/proved the signing hash; the retained signed-transaction hash is not its oracle.

After review, implement the source wrapper/prefix bridge and linked complete-proof gate:

1. Compare the real preimage byte-for-byte with an independent canonical nine-field encoder, then compare Keccak digests.
2. Cover L = 55/56, 255/256, 65535/65536; changing signed/unsigned header width; T = 135/136/137 and later rate boundaries; source alignments and masked suffix cells. Very large u64 prefix shapes need arithmetic-only tests, not fictitious huge-byte fixtures.
3. Changing unsigned data changes the expected preimage/digest; changing only parity/r/s preserves the digest while returned scalar/parity views track the actual envelope. Wrong scalar returns reject.
4. Generate rejected proofs for the old signed prefix, included signature fields, omitted access header, wrong owner/span/prefix byte/byte order, first/tail masks, forged digest/midpoint, missing completion, and trailing bytes. Reject malformed access-list children when decoded semantics are claimed.
5. Run supported full transport modes with actual distinguished-component proof and final opening. Native hash execution alone is not cryptographic acceptance.

## Remaining recovery/fork obligations

Later recovery must consume this exact digest/parity/r/s under the same envelope identity. The header bounds minimally encoded nonempty r/s to 32 bytes, but does not enforce group order. Remaining checks are 0 < r < n, 0 < s ≤ floor(n/2), successful secp256k1 recovery, and sender-address derivation/binding: see [pinned Osaka checks](https://github.com/ethereum/execution-specs/blob/10b6ce9c664e44099bca63387faf88504fa68e1f/src/ethereum/forks/osaka/transactions.py#L702-L749). Transaction low-s rules differ from raw ECRECOVER acceptance ([EIP-2](https://eips.ethereum.org/EIPS/eip-2#specification)). No signature-validity claim or trusted recovery flag is proposed.

The chain/network context must be authenticated and compared with the decoded signed chain identifier; [current fee/value context is explicit caller input](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/Type2FeeValue.lean#L3-L9). The real fixture is [Shanghai and has unverified sender recovery](https://github.com/morgana-gpt/zoltraak/blob/5d6c7abfdd1d5d49a5b8658d9702cb8abcfe2ee5/benchmarks/real-transactions/vectors/rsp-mainnet-18884864-tx0-header.json#L101-L122); current [header gas arithmetic selects Osaka](https://github.com/morgana-gpt/zoltraak/blob/c0fbc098702865fff85535ca544471ce74d128e6/ZoltraakEVM/ZkEvm/WordDsl/TransactionHeader.lean#L3-L8). The type-2 signing domain is shared, but this does not imply cross-fork transaction/block validity. Preserve corpus/source/fork metadata, byte hashes, source/catalogue/compiler/runtime pins, exact boundary/call and proof hashes. Transaction-root membership, authenticated sender/account state, affordability, execution and settlement remain separate connected obligations.
