# Paired state trie walker

Use one call tree for the union of all paths opened during the block.
Each visit covers **one logical prefix on both sides of the update**.
Repeated reads and reverted writes to a slot all end at the same terminal.

## Using the walker

The [stateless block example](evm-block.md) accepts raw RLP node preimages.
WG1 looks up each persistent key on first access. At settlement it merges
those paths and any unchanged siblings into a structured proof. The circuit
checks the same pair of roots for both input methods.

For an explicit opening in a component test, follow these steps.

1. Prepare a [structured proof](../../component-libraries/evm/src/trie/proof.rs)
   for the accounts and slots the execution will use. Include missing keys.
   A full node can run a trace first to discover the set. Supply the siblings
   needed when deletion changes the shape of the trie.
2. Call `proof.seed(&mut coordinator)` before WG1 starts. This loads the
   untrusted initial words and queues the tree. Run execution with the usual
   [journaled storage](../../component-libraries/evm/src/storage.rs).
3. Register `evm::trie::TRIE`, `evm::code::IMAGES`, `evm::keccak::HASHING` and the custom Keccak
   port. After settlement call [`trie::authenticate(b, before, after)`](../../component-libraries/evm/src/trie/mod.rs#L125)
   and `code::close_images(b)` once each. Bind both 256-bit roots to the block statement as EVM integers.
   The [example entry](../../examples/evm_code/program/src/lib.rs) receives
   them as authenticated call arguments.

The walker owns both ends of every persistent slot history in this mode.
Keep `Catalog::open` and manual slot closure for programs that supply their
own boundaries. Combining them for the same keys would duplicate openings.

`Table::Account` indices 0, 1, 2, 3 hold presence, nonce, balance and code
hash. Absent accounts have zeroes for all four and an empty storage root.
The nested storage walk supplies the two storage roots. Zero storage means
absence. Runtime image IDs, warmth and transient storage remain separate.
Execution owns account lifecycle rules.

## Creation and storage reset

Index 4 holds the 24-bit creation transaction for this block. The account
terminal opens it at zero and authenticates its last value. It never enters
account RLP. CREATE and CREATE2 set it inside the child checkpoint. A revert
restores the previous marker and every affected slot.

Use ordinary storage proofs for the original tree. If init or later execution
touches the fresh namespace, wrap the old proof and a second tree in
`Proof::Reset { original, fresh }`. Include a `Proof::Fresh { slot }` for
each accessed key in that second tree, even for reverted writes. The fresh
tree starts at the authenticated empty root. An old, untouched subtree can
remain opaque. An unused fresh tree defaults to `Proof::Empty`.

A zero final marker requires the fresh tree to finish empty and commits the
updated original root. A surviving marker commits only the fresh root.
The creation transaction sees zero original values, including for keys
previously written in the same transaction. The next transaction starts
from committed fresh values.

SELFDESTRUCT journals a deletion flag only for an account created in the
current transaction. A reverting ancestor undoes the flag and the balance
transfer. On success, the account remains callable until settlement. At
settlement the [release workers](../../component-libraries/evm/src/workers.rs)
clear fields 0–3 for each surviving deletion record. Each surviving fresh
write checks the final flag and clears that key if the account was deleted.
This also covers writes made after SELFDESTRUCT. Repeated clears are harmless.

The fresh tree starts empty at creation, so every nonzero key of a deleted
contract has a surviving write. Keeping index 4 set after deletion selects
the emptied fresh tree and prevents old storage from reappearing. A later
transaction may deploy to the same address, replace the marker and reuse
this tree. One fresh proof per accessed key spans all these transactions.

## Worked example

The execution deletes slot A, reads slot C as zero, and leaves B untouched.
The test uses slots 0, 93 and 108 for A, B and C. Their hashed keys begin
with 29, 26 and 2b respectively. The dots stand for the remaining nibbles.

```text
block(pre_state_root, post_state_root)
└─ walk accounts
   └─ account X
      └─ walk storage(X), before_root, after_root
         └─ split at 2
            ├─ 29…   A   7 → absent       match slot history
            ├─ 26…   B   9 → 9            reveal surviving sibling
            └─ 2b…   C   absent → absent  match slot history

before   extension(2) → branch(6: leaf(…, 9), 9: leaf(…, 7))
after    leaf(26…, 9)
```

The diagram omits 13 empty children. Only the old side has a physical branch.
At B, the old leaf encodes the suffix starting at nibble 2. The new leaf
encodes the whole key starting at nibble 0. B has to expose the same path
and value in both encodings. It needs no slot history. This is the
[remaining sibling case](https://github.com/ethereum/go-ethereum/blob/master/trie/trie.go#L623-L665).
Reversing A's change gives insertion.

## Recursive calls

[`Visit::call`](../../component-libraries/evm/src/trie/mod.rs) sends the tree
kind, storage owner, logical depth, right-aligned prefix and two physical
start depths through `call_sync`. Ordered advice selects among a fixed set
of handlers. The call returns two pairs of bytes and length. Length zero
means empty, 1 through 31 means embedded RLP, and 32 means a digest.
References are in serialized order with the first byte low.

At each [split](../../component-libraries/evm/src/trie/mod.rs#L171), prove
the new prefix extends the caller's and make one child call for each digit.
Using a fixed fanout keeps this runnable without DAG lowering. Each side
independently checks the number of occupied children.

| Occupied | Reduction |
| --- | --- |
| 0 | Return empty. |
| 1 | Keep the incoming start depth. Forward the sole child's result. |
| 2–16 | Start child encodings after the split digit. Build a branch in digit order and add an extension for any pending prefix. |

An opaque child can be reused only when both references agree **and both
starts equal the child's depth**. If a side skipped this split, equality of
two hashes alone would let advice pretend the subtree belongs to an
arbitrary digit. Open enough of its head to verify the pending path.
Empty sides use canonical zero lanes. For nonempty sides require
`0 <= start <= depth <= 64`.

For example, suppose both roots contain only `abf… → 9`. A false proof of
absence could forward that entire root to digit 7 and claim f was empty.
The reference in the 7 call still starts at 0, while the call has depth 3.
Opening the leaf exposes the mismatch between `ab7` and `abf`.

A kept inline child must have the exact RLP list header for its length.
This preserves field boundaries even for opaque siblings. The
[encoder](../../component-libraries/evm/src/trie/rlp.rs) constructs canonical
[paths, references and payloads](https://ethereum.org/en/developers/docs/data-structures-and-encoding/patricia-merkle-trie/)
from wire values. Hash the root even if short. The empty root is Keccak
of the single byte `0x80`.

## Extension endpoints

If all queries diverge inside a known extension, WG1 retains its path,
endpoint and serialized child digest in `Proof::Extension`. The
[terminal](../../component-libraries/evm/src/trie/mod.rs) checks the incoming
prefix and `start <= depth <= end < 64` on both sides. It requires
`old_start < end`. The pre-state root thus authenticates a nonempty
extension to this exact digest. As with the rest of the walk, the incoming
root is assumed to describe a canonical state trie.

For each side, re-encode the path from its physical start to the same
endpoint. When an insertion consumes the last nibble, return the digest
directly. The terminal emits no history. A key reaching the branch needs
the branch body, and a moved sibling of unknown kind still needs its head.

## Branch costs

Each child contributes at most 33 bytes. Including the final empty value
and the list header gives at most 532 bytes, or four 136-byte Keccak
blocks with padding. An optional extension needs at most one more.
The [packer](../../component-libraries/evm/src/trie/align.rs) merges halves
of `m` children at a time. Divide the left length into `q*m + r`. Shift the
right half by `r` bytes and shift each of its `m` interleaved byte columns
by `q` positions. Each level makes eight calls to the same checked
0–33 byte shift. The generated branch has eight paths across the four
rate counts and two extension choices. There is no occupancy-mask table.

The table gives independent maxima per branch against `8859dbc6`. These
include all descendant alignment, buffering and Keccak calls. Witness
bits include the Keccak midpoint. The Boolean peak is on a short branch
with an extension, while witness and communication peak on a long one.

| Resource | Previous | Current |
|---|---:|---:|
| Live witness bits | 387,999 | 98,620 |
| Boolean constraints | 270,864 | 41,775 |
| Keccak permutations | 5 | 5 |
| L and R tuples | 51 | 75 |
| Fingerprint words | 3,358 | 1,494 |

The complete block program has 1,035 physical paths and 703,934 static
V-SPARK operations, up from 950 and 639,818. These bounds apply to an
individual merge. Total block cost depends on how many nodes are opened.

## Why a missing read needs a terminal

A touched key must hash to a path under its caller's prefix. In the example
C forces a visit at digit b. Its value contributes an empty reference to
both sides. B proves it belongs under 6 even after compression. Hiding C
would leave its slot history unmatched. An untouched sibling can prove its
unchanged value, but cannot supply a slot history.

The block issues the only account root call. Each split strictly increases
depth up to 64. Only account terminals can start a storage walk. Distinct
digits give disjoint key ranges, and the direction of calls prevents
disconnected cycles.

The [generated witness test](../../examples/evm_code/tests/state/mod.rs) models
the execution boundary with a read and a write, then checks both roots,
local constraints, Keccak permutations and global tuple matching.

```sh
cargo xtask codegen evm_code
cargo test --locked --manifest-path examples/evm_code/Cargo.toml
```
