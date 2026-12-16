# Pure trie integer and compact-path codecs

These six finite pure components encode or validate bounded Ethereum trie
payloads. They operate on values supplied by their caller, without memory,
resource channels, Keccak, node traversal or root authentication. Their output
bytes can be placed in the little-endian node buffers used by the trie service.
The codecs do not choose a node representation or a touched-subtree traversal.

## Definition 1. Scalar and byte representations

A scalar carrier is an unsigned 64-bit integer. A W-bit integer, for W = 64 or
256, is represented by W/64 carriers v₀, … with value Σᵢ vᵢ2⁶⁴ⁱ. Thus EVM
values use their usual four low-limb-first carriers, while a nonce uses one
carrier throughout the 64-bit integer codec.

An encoded byte sequence b of declared size s uses carriers c₀, … such that
byte bⱼ occupies bits 8(j mod 8) through 8(j mod 8)+7 of c⌊ⱼ/₈⌋. Its first
byte is the low byte of c₀. This is a byte-buffer representation, distinct
from the integer representation above. Encoders return zero in every carrier
bit after byte s−1. Decoders ignore every input byte at position s or later.

A declared size, path count or leaf bit is a scalar carrier, not a truncated
private annotation. The components enforce the complete carrier's stated
range. In particular, setting upper bits cannot alias a smaller valid value.

## Definition 2. Canonical integer bytes

For a [W-bit integer](#definition-1-scalar-and-byte-representations) v, write
E_W(v) for its complete canonical RLP integer byte sequence:

| Value | E_W(v) |
|---|---|
| v = 0 | The single byte 0x80 |
| 1 ≤ v < 128 | The single byte v |
| v ≥ 128 | Byte 0x80+B, then the shortest B-byte big-endian representation of v |

Here B is the positive payload byte count, at most W/8. Integer zero is the
empty RLP string, so raw byte 0x00 is rejected. A tagged one-byte payload must
be at least 0x80. Any nonempty payload must begin with a nonzero byte. These
are Ethereum's [RLP integer and short-string rules](https://ethereum.org/developers/docs/data-structures-and-encoding/rlp/).

D_W is the partial inverse of E_W: it accepts exactly one encoding from this
table, with the exact declared size and v < 2ᵂ. It rejects list prefixes,
long-string prefixes, an oversized short-string prefix, a leading zero,
nonminimal tagged singles and an inconsistent declared size. For example,
0x80 decodes to zero, while 0x00, 0x8100, 0x8101 and 0x820080 are invalid.

## Definition 3. Integer pure-call interfaces

The words in these interfaces use [Definition 1](#definition-1-scalar-and-byte-representations).

| Component name | Inputs | Returned words |
|---|---|---|
| `trie_uint256_encode` | v₀, v₁, v₂, v₃ | size, c₀, c₁, c₂, c₃, c₄ |
| `trie_uint256_decode` | size, c₀, c₁, c₂, c₃, c₄ | v₀, v₁, v₂, v₃ |
| `trie_uint64_encode` | v₀ | size, c₀, c₁ |
| `trie_uint64_decode` | size, c₀, c₁ | v₀ |

The maximum encoded size is 33 bytes for 256 bits and 9 bytes for 64 bits.
The encoder computes its payload count from one nonzero bit per input byte.
Counting leading zeros in that small bitmap gives the leading zero *byte*
count directly. The encoder reverses the payload bytes by fixed wiring and
aligns them by one bounded whole-byte shift: five selector bits for 256 bits,
three for 64 bits. A small-value choice produces the 0x80 or raw-single-byte
form without clearing a full-width payload through a separate selection.

The decoder obtains the payload count from the short prefix, reverses a
fixed maximum-width payload window and performs one bounded whole-byte
shift. That shift discards the unused window bytes. Explicit empty/single
selection discards the entire window when there is no tagged payload. Full
64-bit equality enforces the computed encoded size; validation outputs are
constrained to zero and excluded from the pure-call result.

## Definition 4. Nibble path and compact bytes

A nibble path is a pair (p, N), where p is a 256-bit value and 0 ≤ N ≤ 64.
Nibble i, for 0 ≤ i < N, is the four-bit value at bits 252−4i through
255−4i of p. Thus the first nibble is at the most significant end, even
though p's four scalar carriers are low limb first. Bits below these N
nibbles are an ignored input suffix. Let P_N(p) be p with that suffix zeroed.

A leaf bit ℓ is either zero for an extension path or one for a leaf path.
Let o = N mod 2. The compact encoding H(p,N,ℓ) begins with flag nibble
2ℓ+o. For even N, the following nibble is zero, followed by the N path
nibbles. For odd N, the flag is followed immediately by the N path nibbles.
Its byte size is 1+⌊N/2⌋, between 1 and 33. These are the
[Ethereum hex-prefix rules](https://ethereum.org/developers/docs/data-structures-and-encoding/patricia-merkle-trie/#specification-compact-encoding-of-hex-sequence-with-optional-terminator).

The generic codec permits an empty extension, encoded as byte 0x00, and an
empty leaf, encoded as byte 0x20. A node parser must separately reject an
extension with an empty path. Compact bytes here are the raw hex-prefix
payload: the surrounding node's RLP string prefix is a separate operation.

## Definition 5. Compact-path pure-call interfaces

| Component name | Inputs | Returned words |
|---|---|---|
| `trie_compact_path_encode` | p₀, p₁, p₂, p₃, N, ℓ | size, c₀, c₁, c₂, c₃, c₄ |
| `trie_compact_path_decode` | size, c₀, c₁, c₂, c₃, c₄ | p₀, p₁, p₂, p₃, N, ℓ |

The encoder implements [H](#definition-4-nibble-path-and-compact-bytes),
ignoring p's suffix and returning zero carrier padding. It constrains N's
upper 57 carrier bits and ℓ's upper 63 carrier bits to zero, and rejects
N > 64. A count-derived prefix mask keeps exactly the admitted nibbles.
Parity selects only between fixed nibble alignments; it does not drive a
256-way byte-position selector.

The decoder enforces size 1…33, a high flag nibble in 0…3, a zero low
padding nibble in the even case, and reconstructed count
N = 2(size−1)+(flag mod 2) ≤ 64. Consequently an odd 33-byte encoding is
rejected. The input size's upper 58 carrier bits are constrained to zero.
The returned path is P_N(p), with every trailing nibble zero. Bytes after
the declared size cannot influence that returned path.

## Definition 6. Pure-call ownership and refinement obligations

`trieCodecWorkers` supplies exactly the six named definitions in
[Definitions 3](#definition-3-integer-pure-call-interfaces) and
[5](#definition-5-compact-path-pure-call-interfaces). Each evaluation is one
physical component visit. There are no explicit flag alphabets, timestamps,
resource updates, native calls or data-dependent component loops. The only
receive is the ordinary pure-call receipt: component ID, arguments and
returned words under the library's existing pure-call protocol. The linker
must reserve those component IDs against unrelated call receipts.

The following are the mathematical refinement statements intended for later
proof connection; this implementation does not yet provide those proofs:

- D_W(E_W(v)) = v for every v < 2ᵂ. If D_W accepts declared bytes b and returns
  v, then b = E_W(v), comparing exactly the declared bytes.
- Compact decode of H(p,N,ℓ) returns (P_N(p),N,ℓ). If compact decode accepts b
  and returns (p,N,ℓ), then p = P_N(p) and H(p,N,ℓ) = b.
- Changing ignored input suffixes or byte padding does not change the
  returned values; every encoder's output padding is zero.

These are codec obligations. Node shape, child-reference rules, extension
nonemptiness, Keccak binding, account/storage interpretation and authenticated
root transitions remain the responsibility of their respective callers.

## Implementation cost and focused execution evidence

Costs below are measured from the compiled Boolean matrices, including
canonical scalar pins and decoder rejection constraints. Witness words are
the compiler’s complete per-visit witness allocation. There are zero native
rows and no sends;
each component has one pure receipt receive.

| Component | Boolean rows | Terms | Witness words | Maximum receipt words |
|---|---:|---:|---:|---:|
| `trie_compact_path_encode` | 876 | 3,162 | 18 | 14 |
| `trie_compact_path_decode` | 827 | 3,873 | 18 | 14 |
| `trie_uint256_encode` | 1,802 | 10,699 | 33 | 12 |
| `trie_uint256_decode` | 1,649 | 11,693 | 31 | 12 |
| `trie_uint64_encode` | 314 | 1,485 | 6 | 6 |
| `trie_uint64_decode` | 365 | 1,655 | 8 | 6 |

Standalone diagnostic lowerings measure a 256-bit, five-selector whole-byte
alignment at 1,280 rows, versus 192 rows for the 64-bit, three-selector
alignment. Leading-byte detection through a byte bitmap costs 459/89 rows
for 256/64 bits; counting individual leading bits before dividing by eight
would cost 1,929/299 rows. The compact prefix mask costs 234 rows, mask plus
path application 490 rows, and the parity-only fixed nibble alignment 256
rows. These are separate measurements; shared subexpressions mean they must
not be added to reconstruct a complete kernel's cost. The wide variable
alignment is the largest remaining integer-codec cost and an explicit
candidate for backend or specialized-call review.

Temporary execution artifacts retain actual matrix frames and pure receipts
for boundary values, byte-width transitions, mixed limbs, both leaf bits,
empty/odd/even/full 64-nibble paths, ignored suffixes and padding, and malformed
size/prefix/minimality cases. Independent Python `rlp` and `trie` libraries
construct the expected bytes. All 80 accepted evaluations satisfy their actual
matrix equations and close their exact pure receipts with zero residuals;
35 malformed inputs are rejected by actual matrix constraints. The six final
components are exported alone in
`/tmp/evm-trie-codecs-workers.json`; measured costs are in
`/tmp/evm-trie-codecs-costs.csv`, diagnostics in
`/tmp/evm-trie-codecs-diagnostics.json`, and executable results and frames in
`/tmp/evm-trie-codecs-report.json` and `/tmp/evm-trie-codecs-frames.json`.
No test source or Boolean refinement proof is added to the repository.
