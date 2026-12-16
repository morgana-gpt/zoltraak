# Concrete trie authentication and paired multiopen

This is the state-root boundary of the [concrete component library](Concrete.md).
A component constrains a finite local matrix and matched permutation messages.
The implemented pieces are node hashing, secure-key hashing, bounded byte
codecs, [local node parsing](Concrete-trie-nodes.md),
[lazy leaf decoding](Concrete-trie-leaves.md) and the
[concrete traversal stages](Concrete-trie-work.md), with cached child
references and bounded leaf-value views.
The complete paired traversal described below remains the selected
implementation plan. Mixed branch/path traversal, unchanged-frontier
comparison and account/storage terminal binding have concrete matrices.
[Storage witness routing](Concrete-trie-storage-traversal.md) is implemented.
Account routing and root integration remain unfinished.
No traversal theorem or complete state-authentication implementation is claimed.

The plan follows the sparse paired construction inspected in the
[supplied Morglir archive](Morglir.md#scope-of-the-review). That archive has no
verified published commit. Its source is reference material; the concrete
matrix implementations and message sizes must be supplied in this library.

## Definition 1. Secure path and prefix

A **secure path** is the 64-nibble, most-significant-first representation of
Keccak(address bytes) for an account, or Keccak(slot bytes) for storage. An
address has 20 big-endian bytes; a slot has 32 big-endian bytes.
A **prefix** p consists of the first d nibbles, with 0 ≤ d ≤ 64.

The pure `trie_hash_address` and `trie_hash_slot` components compute these
hashes through one distinguished Keccak-f visit. Padding and byte order are
fixed wiring. Address input has three low-first limbs with a canonical
32-bit top limb; a slot has four full limbs. Results are four low-first EVM
hash limbs. The components use 32 and 0 Boolean rows respectively, in addition
to their native permutation visit. They do not call the variable-tail helper.

## Definition 2. Reference and virtual cursor

A **reference** is empty, a 32-byte digest, or inline RLP bytes of length less
than 32. The root is a digest even when its node is shorter than 32 bytes.
A hashed non-root child must open to at least 32 encoded bytes.

A **node view** identifies immutable encoded bytes and their exact extent.
Hashed openings use the [node buffer](Concrete-node-hash.md); an inline
reference already contains at most 31 bytes. Node buffers are bounded by 532
bytes and use globally fresh owners. Full node bytes and account values do
not need to be carried in every recursive call message.

A **virtual cursor** represents a leaf or extension after some of its compact
path has been consumed. It reuses the authenticated value or child reference.
It permits the paired traversal to compare tries whose path compression
changes during insertion or deletion. Consuming a virtual prefix does not
require hashing a newly constructed intermediate node.

## Definition 3. Paired work

**Paired work** at prefix p relates an old subtree and a proposed new subtree,
together with the account/storage rows to authenticate below p. The witness
supplies proposed new encoded nodes. Their hashes, syntax and relation to the
execution's final values are checked by the component tree.

The concrete [work message](Concrete-trie-work.md#definition-3-work-message)
carries its role, storage owner and generation, old/new cursors, prefix/depth,
selected-key count and selected-key boundary suffixes. Its precise cursor
forms and alignment conventions are defined on that page. Resource boundary
parameters identify the initial and final values. Count partitions and
initial/final resource rows remain obligations of the eventual leaf contracts.

This organization shares an opened prefix across all requested keys beneath
it. A read-only subtree can still require work even when its old and new
references are equal: the reads must be authenticated.

## Definition 4. Work cases and calls

* **Untouched frontier.** No requested rows lie below p. The old and new
  frontier references, or equivalent virtual heads, must agree. No recursive
  opening is needed.
* **Shared opening.** Equal old/new references with requested rows use one
  authenticated opening and continue through both views of those same bytes.
* **Branch.** A component selects k active child digits, in strictly increasing
  order, and makes one child call for each. The other frontier references
  agree. Child counts sum to the parent counts. There are at most sixteen
  children; arity conformations suffice without a family for every child mask.
* **Path jump.** One child call consumes a nonempty common path segment.
  Virtual cursors account for differing compression on the two sides.
* **Value.** At depth 64, the actual raw address or slot hashes to the complete
  secure path. The old and new decoded values are bound to the corresponding
  resource histories. An account value additionally invokes the paired storage
  subtree for that account's old/new storage roots.

Shared/individual openings, shared/distinct/mixed branches, maximal path jumps,
frontier comparisons and storage terminals now have
[concrete components](Concrete-trie-work.md#definition-7-other-implemented-stages).
Recursive stages leave child work as explicit outgoing obligations.
[Storage witness routing](Concrete-trie-storage-traversal.md) is implemented.
Account routing and root integration remain unfinished.

The component call tree carries recursion. Small bounded RLP/hash loops remain
local implementations of node opening. Their per-buffer history state is
separate from the recursive subtree arguments.

## Definition 5. Canonical node obligations

An opening must bind its exact encoded bytes to its digest or inline reference.
Its parser must enforce canonical RLP, exact node extent and node shape:

* A branch has sixteen child fields and an empty seventeenth field, and at
  least two nonempty children. Its depth is less than 64.
* A leaf's path consumes exactly the remaining secure path. Its value is
  nonempty and decoded with the appropriate account or storage codec.
* An extension has a nonempty path shorter than the remaining path and a
  branch child. This last condition prevents alternative path compression
  from producing different roots for the same map.
* Inline and hashed children obey the size rule in
  [Definition 2](#definition-2-reference-and-virtual-cursor). Compact paths
  obey their flag, odd/even padding and 64-nibble bounds.
* Account nonces fit 64 bits, balances fit 256 bits, and storage/code roots
  have exactly 32 bytes. Present storage values are nonzero canonical scalars;
  zero storage is represented by absence.

The [six pure codecs](Concrete-trie-codecs.md) supply compact-path and integer
encoding/decoding. These codecs alone do not certify node shape.
Extension/branch topology remains a traversal obligation.

The [node parser](Concrete-trie-nodes.md#definition-2-parsed-node-summary)
now checks the local empty/branch/extension/leaf shape, HP encoding, reference
outer forms and exact byte extent. Traversal must bind remaining path depth,
establish extension-child branch kind and authenticate each selected value.

The [account-value codecs](Concrete-trie-account.md) encode and decode the
canonical RLP list of nonce, balance, storage root and code hash. They operate
on the account value's bytes, before the leaf's enclosing RLP string is
checked. They do not authenticate resource rows, code bytes or storage roots.

An extension's branch-child check needs an authenticated node-kind fact,
even when that child lies outside the requested key paths. An equal digest
or a witness-supplied kind bit alone does not certify this fact. Reuse an
existing opening when available; otherwise a bounded lookahead opening is
required. Its cost belongs in the traversal accounting.

## Definition 6. Child-reference outer decoder

`trie_child_reference_decode` is an implemented pure component. Inputs are
available parent bytes followed by five little-endian byte carriers. The
available count must fit ten bits and be at most 532. Only the first encoded
child reference is consumed; following bytes are ignored.

| First byte | Consumed bytes | Reference kind | Payload |
| --- | ---: | --- | --- |
| `0x80` | 1 | 0: empty | Zero |
| `0xa0` | 33 | 1: hash | The following 32 bytes as an EVM word |
| `0xc0`–`0xde` | first byte − `0xc0` + 1 | 2: inline | The complete encoded item, left-aligned in one EVM word |

Other prefixes and items extending beyond the available count are rejected.
Results are consumed bytes, reference kind, inline byte length and four
low-first EVM payload limbs. Empty/hash inline length is zero. Inline payload
padding is zero. The kernel validates the outer reference form; the inline
node's contents still require the [node obligations](#definition-5-canonical-node-obligations).
It uses 737 Boolean rows and 2,651 terms, with a fifteen-word pure call receipt.

## Definition 7. Authenticated outer header

The four `trie_node_header_*` components consume a
[node-hash completion](Concrete-node-hash.md#definition-2-request-allocation-and-response),
read word zero of that same buffer and decode its outer RLP header. They bind
the exact encoded size directly to the completion's size. Their forms are
the empty trie `0x80`, a short list `0xc0`–`0xf7`, a list with prefix `0xf8`
and payload size 56–255, or a list with prefix `0xf9` and payload size 256–529.
The total encoded size is at most 532. Other forms and nonminimal lengths
are rejected.

Their matched result is
`[73, run, ticket, buffer, 0, encodedSize, nextClock, headerSize, payloadSize, isList, 0, digest[4]]`.
The zero is the base offset of this hashed node. `isList` is zero only for
the empty trie. The next clock is one greater than the supplied completion
clock. The full EVM digest is bound to the completion and preserved in the
result. The unchanged memory word is written at the completion clock, after
checking its previous timestamp is smaller and the next clock does not wrap.
All later reads must continue these histories before declarations close them.

Physical inputs are `run,ticket,buffer,unusedSize,completionClock`, four
little-endian limbs of word zero, its previous timestamp, and four-limb digest. The former
size input is unused: the RLP-derived size is bound directly to the completion.
These components certify outer syntax and extent. They do not count fields,
decode compact paths or validate child-node shape.

| Form | Boolean rows | Boolean terms |
| --- | ---: | ---: |
| Empty trie | 137 | 648 |
| Short list | 202 | 964 |
| One-byte long-list length | 181 | 839 |
| Two-byte long-list length | 203 | 945 |

## Definition 8. Resource and control composition

The [storage terminals](Concrete-trie-storage-value.md) declare authenticated
initial values and close the execution's final current/original values.
The [account terminals](Concrete-trie-account-value.md) do the same for owned
account fields, bind code manifests and authorize their storage subtrees. Transient storage and warmth have their own
initialization contracts; they are not persisted in the account/storage trie.
Account deletion and storage clearing must follow the actual lifecycle state.
Root failure includes rollback and sticky-touch cleanup before choosing the
final account map.

Each recursive call is a matched message carrying the relevant arguments and
claims. Parent/child wiring, strict digit ordering, count conservation and
decreasing remaining depth must make the call graph rooted and finite.
Any same-depth normalization stage needs its own fixed decreasing stage rank.
A bounded local parser loop must also have explicit progress. These conditions
are required in addition to the permutation equation.

Node opening must also establish the hash service's
[full claim linkage](Concrete-node-hash.md#definition-2-request-allocation-and-response).
The completion, header and parsed summary carry the full digest or literal
claim. Reused tickets therefore cannot substitute a different hash claim.
Fresh view IDs separately establish reference-cache key uniqueness.

Channel ownership covers every possible emitted call payload. The complete
library uses the [PermCS interface](Concrete.md#constraint-system-level),
including witness-selected handlers. The [work layouts](Concrete-trie-work.md)
now fix work channel flag 81 and local branch flags 82/83/84, with 37/24/25/39-word tuple
bounds. Remaining account/root integration still needs its components.

## Definition 9. Cost and refinement targets

Let U be the nodes opened for the union of requested paths on the two sides,
including any additional canonicality lookahead required above.
The intended opening cost scales with U, with shared old/new openings counted
once. It includes at most four Keccak-f visits per hashed 532-byte node,
bounded parsing work per opened node and one secure-key hash per authenticated
raw leaf key. Unchanged frontier subtrees contribute their references.
This cost still needs the concrete traversal's visit/row accounting.

Soundness must show that accepted complete paired work authenticates exactly
the claimed initial/final rows and preserves every unselected frontier,
unless actual distinct key/node preimages exhibit a Keccak collision.
Completeness must construct the component tree from valid old/new tries,
execution resource histories and sufficient fresh IDs/clocks. Canonicality
must make the updated root unique for the resulting map. These proof
connections remain deferred until implementation and cost review.
