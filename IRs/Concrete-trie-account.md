# Pure account-value RLP codecs

These two finite pure components encode or validate the account value stored
inside an Ethereum state-trie leaf. They operate on an account tuple or its
encoded bytes. They do not read resource histories, hash a node, authenticate
a state root, decide account existence or traverse the trie. The account
value's enclosing leaf RLP string remains a separate parser operation.

## Definition 1. Account tuple

An account tuple is (nonce, balance, storageRoot, codeHash), with
0 ≤ nonce < 2⁶⁴ and balance, storageRoot, codeHash in [0,2²⁵⁶).
Its thirteen scalar carriers are
(nonce, balance₀,…,balance₃, storageRoot₀,…,storageRoot₃, codeHash₀,…,codeHash₃).
Each four-carrier value uses the low-limb-first
[integer representation](Concrete-trie-codecs.md#definition-1-scalar-and-byte-representations).
The roots are serialized as exactly thirty-two big-endian bytes, including
leading zeros. The nonce uses a 64-bit data path throughout.

These are the four [Ethereum account fields](https://ethereum.org/developers/docs/accounts/).
The codec accepts every tuple in these numeric bounds. Whether a root or
code hash is authenticated, and whether a tuple represents a present or
absent account, are separate caller obligations.

## Definition 2. Account bytes

Let E₆₄ and E₂₅₆ be the
[canonical integer encodings](Concrete-trie-codecs.md#definition-2-canonical-integer-bytes).
Let BE₃₂(x) be exactly thirty-two big-endian bytes for x. The account bytes are
RLP([nonce, balance, BE₃₂(storageRoot), BE₃₂(codeHash)]).

More explicitly, let n be the size of E₆₄(nonce), b the size of
E₂₅₆(balance), and P = n+b+66. The bytes are
0xf8 ∥ byte(P) ∥ E₆₄(nonce) ∥ E₂₅₆(balance) ∥
0xa0 ∥ BE₃₂(storageRoot) ∥ 0xa0 ∥ BE₃₂(codeHash).
Here 1 ≤ n ≤ 9, 1 ≤ b ≤ 33, 68 ≤ P ≤ 108, and total size is P+2,
between 70 and 110 bytes. The fixed 66-byte suffix contains the two complete
root strings, including both 0xa0 prefixes. The outer list therefore always
uses the minimal one-byte long-list length form, 0xf8 followed by P.

There are exactly four list fields. The nonce and balance obey integer
minimality, including zero as 0x80 and raw single bytes only for 1…127.
The two root prefixes are exactly 0xa0. Leading zero bytes in a fixed-width
root are valid; leading zeros in a nonempty scalar payload are invalid.
These follow the [RLP rules](https://ethereum.org/developers/docs/data-structures-and-encoding/rlp/).

## Definition 3. Pure-call interfaces

`trie_account_encode` takes the thirteen carriers of the
[account tuple](#definition-1-account-tuple) and returns
(size, carrier₀,…,carrier₁₃). The carriers encode the
[account bytes](#definition-2-account-bytes) with the first byte in the low
byte of carrier₀, using the
[little-endian byte-buffer representation](Concrete-trie-codecs.md#definition-1-scalar-and-byte-representations).
Every bit after the declared size is zero.

`trie_account_decode` takes (size, carrier₀,…,carrier₁₃) and returns the
thirteen account-tuple carriers. It ignores carrier bytes at or after size.
It accepts exactly the canonical account bytes of Definition 2: the exact
outer prefix and length, exact declared size, canonical bounded scalars and
both fixed-width root strings. The declared size is checked as a complete
64-bit carrier; upper bits cannot alias a valid shorter account. An extra,
missing, shortened or enlarged field cannot satisfy the exact extent checks.

Both definitions have a thirty-word pure-call receipt: the existing protocol
header plus thirteen arguments and fifteen results, or conversely. There are
no private result-hint arguments. `trieAccountWorkers` supplies these two
names. No explicit resource flags, timestamps, writes, native accelerators or
recursive component calls are used. Linkers must reserve the pure component
IDs against unrelated call receipts.

## Definition 4. Encoding implementation

The scalar expressions inline the same byte-bitmap classification, canonical
cases and narrow byte wiring used by the
[scalar codecs](Concrete-trie-codecs.md#definition-3-integer-pure-call-interfaces).
The nonce is encoded in its own 64-bit window. The account codec retains the
exact public interface of Definition 3 without exposing scalar-call result
hints or changing the compiler's call mechanism.

The encoder combines the balance's scalar alignment and its position after
the nonce. Let z be its leading zero byte count and n the encoded nonce size.
After reversing the balance bytes, the required shift relative to byte two
of the scalar prefix is n−1−z. That shift is implemented by one bounded
rotation inside a forty-byte window. Its right-rotation count is
z+1−n when nonnegative, or z+1−n+40 otherwise, always in 0…39.
The initial eight upper bytes are zero. A right shift removes only leading
zero bytes; a left shift moves at most eight bytes into that upper padding.
Thus the circular operation introduces no wrapped nonzero byte. For integer
zero and raw singles, only the input's low seven payload bits need clearing;
the tag supplies the complete scalar encoding. The balance tag is positioned
separately in a ten-byte window.

The two root strings are wired as a fixed 66-byte suffix. Their byte offset
is 4+(n+b−2), with a six-bit variable part in 0…40. One bounded suffix shift
places them; no nonce-length × balance-length conformation family is created.
The header, scalar prefix and suffix occupy disjoint admitted byte intervals.

## Definition 5. Decoding implementation

The decoder first reads the nonce at constant byte offset two. Its encoded
size selects only the balance tag and first payload byte, rather than moving
the entire maximum balance window merely to read these two bytes. The scalar
prefixes determine n and b and are checked for their canonical integer forms.

The exact-size equality authenticates the declared end position. The root
suffix starts sixty-six bytes before that end, so its variable byte offset
from byte four is size−70. The decoder uses this directly for wide window
selection; it does not rebuild the wide selector through an already selected
balance tag. Full declared-size equality still binds that selector to n+b.

A window selector resolves its six offset bits from high to low. After each
fixed choice it retains only the result window plus the still-possible low
offset. For a 66-byte result, the successive window sizes are
97,81,73,69,67,66 bytes. This computes the requested bytes without shifting
the entire source at every stage.

The thirty-two bytes immediately before the suffix contain the balance
payload at their big-endian end. Twenty-eight literal leading zero bytes
handle accounts where this window begins before byte zero. A payload-count
mask removes any preceding header/nonce/tag bytes. Raw singles and integer
zero use the scalar's selected tag case. No second full-width balance
alignment is needed. The root strings are decoded by fixed byte reversal,
after checking their two 0xa0 prefixes.

## Definition 6. Refinement obligations

Write A for the encoder function of
[Definition 2](#definition-2-account-bytes), and D for the partial account
decoder. The intended later proof statements are:

- D(A(a)) = a for every [account tuple](#definition-1-account-tuple) a.
- If D accepts declared bytes x and returns a, then x = A(a), comparing
  exactly the declared bytes.
- Changing decoder carrier padding does not change acceptance or the returned
  tuple; every encoder returns zero carrier padding.

The finite matrices and witness recipes are implemented. These refinement
proofs remain deferred. Leaf wrapping, node shape, trie authentication,
account existence/deletion, balance histories and code/storage-root binding
remain outside these pure codec statements.

## Measured cost and execution evidence

| Component | Boolean rows | Boolean terms | Witness words | Receipt words |
|---|---:|---:|---:|---:|
| `trie_account_encode` | 6,795 | 89,230 | 120 | 30 |
| `trie_account_decode` | 6,386 | 61,187 | 114 | 30 |

Witness words are the compiler's complete per-visit allocation. Each evaluation
is one component visit with one pure receipt receive. There are no sends,
native rows, helper visits or data-dependent loops.

The initial direct bounded-shift implementation used 7,264/7,975 rows and
84,600/150,396 terms for encode/decode. Combining balance alignment reduces
encoder rows, with a modest term increase retained explicitly in the table.
Reading the declared end through exact-size matching avoids dense derived
wide selectors. Trimmed decoder windows remove additional redundant stages.

Standalone measurements separate the main costs:

| Subexpression | Boolean rows | Boolean terms |
|---|---:|---:|
| Nonce scalar encoding | 314 | 1,485 |
| Standalone balance scalar encoding | 1,802 | 10,699 |
| Encoder root-suffix alignment | 3,907 | 29,399 |
| Fused balance rotation, excluding scalar metadata | 1,816 | 15,376 |
| Balance-tag placement | 192 | 696 |
| Decoder root window, trimmed | 3,624 | 30,824 |
| Decoder balance-header window, trimmed | 152 | 832 |
| Decoder balance-ending window, trimmed | 1,832 | 13,440 |
| Balance payload mask | 109 | 456 |

The complete encoder does not pay both standalone balance encoding and its
fused rotation: the unused standalone payload alignment is absent. Likewise,
the decoder uses scalar metadata/validity expressions with an ending window,
not the complete standalone balance decoder. Shared gates and overlapping
windows mean these standalone measurements must not be added as a full-kernel
cost decomposition. They identify the scale of scalar handling versus byte
placement. Root-suffix alignment remains the largest measured assembly cost
and an explicit efficiency-review item; no cheaper backend primitive is
assumed.

Temporary actual-matrix executions cover the full nonce payload widths 0…8 ×
balance payload widths 0…32, raw-byte 127/128 transitions, maximum
values and patterned roots. Independent Python `rlp.encode` constructs every
expected account. Encoder padding is compared completely, and decoder padding
is filled with unrelated bytes. Malformed scalar encodings, oversized integer
payloads, wrong root lengths, wrong list form, wrong length/declared size and
extra/missing fields are rejected by the actual constraints. All 608 accepted
evaluations (304 tuples, encoded and decoded) satisfy the actual matrices
and their pure receipts close with zero residuals. All 25 malformed inputs
are rejected.

The focused export is `/tmp/evm-trie-account-workers.json`; costs and
standalone measurements are `/tmp/evm-trie-account-costs.csv` and
`/tmp/evm-trie-account-diagnostic-costs.csv`. Executable results and frames are
`/tmp/evm-trie-account-report.json` and `/tmp/evm-trie-account-frames.json`.
No source test suite or proof implementation is added.
