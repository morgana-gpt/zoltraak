# Canonical RLP headers and type-2 field views

This source operates on admitted immutable byte images in the canonical Word DSL. A word is a 64-bit value; four little-endian limbs hold one 32-byte input cell in network byte order. A history identifies the input namespace, globally fresh owner, physical cell index, timestamp and exact four-limb value. A callable receipt binds its listed logical arguments and results; physical cell data and previous timestamps are advice authenticated by actual histories.

This is header reading and field-view construction. It introduces no decoded-envelope predicate, admission flag, signature result or transaction-launch authority. Both new Lean modules and the sixteen-body export compile. One complete 99,544-byte proof covers eighteen positive cases; twenty-one actual false proofs reject. The exact source/runtime/input hashes are retained separately from the generated proof binaries.

## Definition: admitted byte image

An admitted byte image has an owner and exact byte length E. Its physical cells are indices 0 through ceil(E/32)−1, with only the last partial cell zero padded. Typed namespace-2 declaration providers bind each word to an exact public input fact. The byte length and fresh owner belong to the admitted image boundary; rounded physical length is not substituted for semantic length.

The reader requires no extra zero sentinel. If the next physical cell does not exist, every coordinate of that interaction is zero and every consumed next-word limb is masked to zero. Arbitrary inactive payload and timestamp advice cannot influence a result or create a resource access.

## Definition: item-header result

For byte-image owner o, original end E, item start s, containing payload end C and read clock t, the callable is

`rlp_item_header(o, E, s, C, t) → (payload_start, payload_length, item_end, is_list, first_payload_byte)`.

It requires 0 ≤ s < C ≤ E and checked full-width arithmetic. The result identifies one canonical RLP item header at s, with item_end = payload_start + payload_length ≤ C. The kind flag is one for a list and zero for a byte string. The first payload byte is the actual byte at payload_start when the payload is nonempty, and zero otherwise. For a list this is only its first encoded child byte; it does not assert that the children form a valid RLP sequence.

The header follows the [RLP encoding rules](https://ethereum.org/developers/docs/data-structures-and-encoding/rlp/). Byte strings below length 56 use short form, except that one byte below 128 is encoded as itself. Long form has a nonzero leading length byte and payload length at least 56. A list's header follows the corresponding list-prefix rules; canonicality of its children is a separate recursive obligation.

## Definition: header shape

Three source shapes share one callable interface. Each has four checked alignments for s mod 32, using a shared word-window fragment.

| Shape | Actual prefix | Result |
| --- | --- | --- |
| Singleton | 0x00 through 0x7f | Byte string with payload_start = s, length 1 |
| Short | 0x80 through 0xb7, or 0xc0 through 0xf7 | Prefix kind bit selects string/list; low six bits give length 0 through 55 |
| Long | 0xb8 through 0xbf, or 0xf8 through 0xff | Prefix kind bit selects string/list; one through eight big-endian length bytes give the complete payload length |

The implementation choice is witness supplied, and the circuit constrains it through the actual prefix. The short string 0x81 followed by a byte below 128 rejects. A long header rejects a leading-zero length or length below 56. Payload-end overflow rejects instead of wrapping. An RLP byte string containing byte zero is valid; interpreting it as an unsigned zero is a separate integer-minimality check.

## Definition: input-history reads

The reader extracts the first physical index and byte offset from s. The physical limit is ((E−1) >> 5) + 1, after checked nonempty/end conditions; it avoids E+31 overflow over the full 64-bit domain. The next cell is active exactly when its index is below that limit. Both active previous timestamps must be strictly less than t, and both readonly histories advance to t.

A 32-byte window aligns the prefix and at most eight length bytes. Bounded shifts decode the complete long length; no result is replaced by its low bits. A short header's first byte is masked for empty payloads. Reading a neighboring byte to perform a gated canonicality check never grants ownership of an undeclared cell.

## Definition: type-2 header sequence

`type2_header_sequence(owner, E, base_clock)` reads the actual byte at offset zero and requires 0x02. It calls the item-header reader for the outer list at offset one and then exactly twelve ordered field headers from the [EIP-1559 signed-envelope format](https://eips.ethereum.org/EIPS/eip-1559#specification). The final field end must equal the outer end and E.

The type byte reads at base_clock; outer and field headers read at checked base_clock+1 through base_clock+13. The returned next clock is base_clock+14. Repeated reads of the same cell therefore use distinct actual timestamps.

| Field order | Byte view | Header-level constraint |
| ---: | --- | --- |
| 0 | chain | Canonical unsigned integer, at most 32 bytes; chain equality remains separate |
| 1 | nonce | Canonical unsigned integer, at most 8 bytes |
| 2, 3 | priority, fee | Canonical unsigned integers, at most 32 bytes |
| 4 | gas | Canonical unsigned integer, at most 8 bytes; complete gas policy follows decoding |
| 5 | destination | Byte string of length zero or 20; zero length defines is_creation |
| 6 | value | Canonical unsigned integer, at most 32 bytes |
| 7 | data | Byte string, with exact original start and full length |
| 8 | access | List header only; child tuples, address/key widths and counts remain pending |
| 9 | parity | Canonical unsigned value zero or one |
| 10, 11 | r, s | Nonempty canonical unsigned integers, at most 32 bytes; curve-order/low-s checks remain pending |

Canonical integer zero uses an empty string. Every nonempty integer has a nonzero first payload byte. This source returns views of those fields, not guessed decoded fee, nonce, value or signature integers.

The exact 26-word return order is `[next_clock, chain_start, chain_length, nonce_start, nonce_length, priority_start, priority_length, fee_start, fee_length, gas_start, gas_length, destination_start, destination_length, value_start, value_length, data_start, data_length, access_start, access_length, parity_start, parity_length, r_start, r_length, s_start, s_length, is_creation]`. The owner and E are already bound by the callable's arguments. Root's separate byte-count protocol can consume the data view at slots 15/16 and start at returned clock slot zero. No counter channel is allocated by these sources.

## Real input and remaining boundary

The pinned RSP mainnet transaction zero of block 18,884,864 has 964 signed bytes. Its outer payload is [4,964); data payload is [52,111), length 59; access-list payload is [114,897), length 783. All original signed bytes, field offsets and the source Shanghai profile are retained. These envelope rules do not relabel that block as Osaka-valid.

The complete proof uses the actual first-cell type read, thirteen real header calls and typed immutable-input providers. It separately challenges short/long minimality, prefix conformation, containment, full-width overflow, numeric leading zeros/widths, destination and parity rules, actual byte facts and claimed output views. Header-level list containment is not canonical access-list traversal. Full integer decoding, access-list children/counts, chain equality, signing hash, signature recovery, account/state admission, fee purchase, root lease and settlement remain separate producers.

The singleton, short and long readers use 50, 62 and 67 committed primary words per visit respectively. The type-2 sequence uses 121. Four public alignment bodies share each header shape; the list/string bit stays a checked value within the short and long shapes. These are concrete implementation counts, not a claim that header parsing has been optimized completely.

## Published implementation and gate

The [item-header interface and returned fields](https://github.com/morgana-gpt/zoltraak/blob/359717bea1690d3fac3187cae04cfb4da1713d81/ZoltraakEVM/ZkEvm/WordDsl/RlpHeader.lean#L24-L52), [actual word access and absent-cell masking](https://github.com/morgana-gpt/zoltraak/blob/359717bea1690d3fac3187cae04cfb4da1713d81/ZoltraakEVM/ZkEvm/WordDsl/RlpHeader.lean#L67-L119), and [type-2 field/return order](https://github.com/morgana-gpt/zoltraak/blob/359717bea1690d3fac3187cae04cfb4da1713d81/ZoltraakEVM/ZkEvm/WordDsl/Type2Header.lean#L15-L34) are published together. These sources have no additional resource channel and no backend change.

The complete gate binds the original RSP byte image SHA256 `dc81355e857270fbf6ab2dc85ac1f895b0ee5d7457c550f59242b800960cbd51`. The exported sixteen-body source directory has SHA256 `1af21efeb5d6a9868bcb0936deba1bb94f94cb9e4b02e8ddb5d8e8629de54bd5`. The original field views match the expected 26 slots, with data [52,111), and the actual histories close through typed input declarations. The source/export/fixture/Rust gate passed manually and then through the published from-Git wrapper. The wrapper rebuilt all six Lean dependencies; all six retained source, fixture, row, boundary, proof and report files are byte-identical, including every positive and false-proof outcome.
