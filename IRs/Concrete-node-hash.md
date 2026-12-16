# Concrete bounded node hash

Here a **node** means an RLP-encoded node of the account or storage
Merkle-Patricia trie. Its **node buffer** holds the encoded bytes used by
state authentication. It connects checking the node's hash to parsing those
same bytes; it is not a general cache of Keccak requests and results.

## Definition 1. Node bytes and expected digest

A node buffer is an immutable byte string B of length s, where 1≤s≤532.
This service checks Keccak256(B)=H. It does not parse RLP, establish a
trie path, or authenticate a root. A caller supplies the expected digest H
from its own authenticated boundary. No hash oracle is assumed.

A typical use is:

1. Traversal has an expected node hash H from the root claim or an opened
   parent's child reference.
2. The witness supplies encoded bytes B in a fresh immutable buffer, using
   at most seventeen 32-byte words in memory namespace 20.
3. The hash components check Keccak256(B) = H through the distinguished
   Keccak relation and emit a completion binding H to that buffer.
4. The [RLP parser](Concrete-trie-nodes.md#definition-1-source-view) reads the
   same buffer to derive its branch/extension/leaf shape and references.
   Traversal then checks the path and selected child/value. Parsing cannot
   silently switch to another byte string with a different buffer owner.

The buffer stores the **preimage bytes**. The 25-lane Keccak sponge state
belongs to the [hash cursor](#definition-4-block-matrices), not the buffer.
Parsed child references and decoded leaf values have their own histories;
they are separate from the raw byte storage.

Each [hash-start visit](https://github.com/morgana-gpt/zoltraak/blob/7144ef8c8b97ce28101ce36e57a7d3ffe261fc01/ZoltraakEVM/ZkEvm/Circuit/NodeHash.lean#L112-L135)
allocates a fresh buffer. There is no global digest-to-buffer lookup that
automatically deduplicates repeated hash requests. The
[shared trie-opening component](https://github.com/morgana-gpt/zoltraak/blob/7144ef8c8b97ce28101ce36e57a7d3ffe261fc01/ZoltraakEVM/ZkEvm/Circuit/TrieSharedOpen.lean#L50-L66)
can instead open a common old/new node once and use its parsed view for both
traversal cursors. Short inline references take the separate
[literal path](Concrete-inline-nodes.md), with no separate node buffer or
additional Keccak call.

The expected digest is a numeric EVM 256-bit word with four 64-bit limbs in
least-significant-first order. If the conventional digest bytes are
h₀,…,h₃₁, digest limb 0 is the big-endian integer h₂₄…h₃₁ and limb 3 is
h₀…h₇. The Keccak native relation returns little-endian digest lanes in byte
order; the final matrix reverses both bytes in each lane and the four lanes
before comparing with H. This is a static wire permutation and introduces
no variable byte-selection circuit.

[Node memory](#definition-3-node-memory-and-clocks) instead stores the bytes
little-endian within each word: byte j is in limb⌊j/8⌋ at bit 8(j mod 8).
These two distinct representations are deliberate.

## Definition 2. Request, allocation and response

The external request is:

`[12, run, ticket, digest0, digest1, digest2, digest3]`.

The successful response is:

`[11, run, ticket, bufferOwner, byteSize, endClock, digest0, digest1, digest2, digest3]`.

The service also consumes `[27, nextOwner]` and emits `[27, nextOwner+1]`.
This is the same global allocator used for EVM frames and code handles,
without a run field. It requires 0<nextOwner<2⁶⁴−1. Owner 0 is reserved and
increment cannot wrap. The allocated bufferOwner is nextOwner.

Memory tuples omit run, so a per-run allocator would let two runs declare
conflicting histories under the same buffer owner. There is no per-run
node allocator or `node_allocator_anchor` anymore. The environment supplies
one globally owned allocator chain; independent runs may not initialize it
separately. This shared chain, rather than the run label, guarantees fresh
node identities. The response carries the complete expected digest claim,
not just (run,ticket). Requests may reuse the same (run,ticket), including
simultaneous requests for different hashes: the full digest remains bound to
the opened owner and is passed to later consumers. Ticket uniqueness is not
a hash-claim binding assumption. Identical full request tuples may be matched
in any order, which introduces no distinction between their hash claims.

The physical `node_hash_start` input layout remains eight scalars:

`[run, nextOwner, ticket, byteSize, digest0, digest1, digest2, digest3]`.

Start checks the size and allocator bounds, allocates once, emits the
[hash cursor](#definition-4-block-matrices), and emits an immutable
[declaration demand](#definition-5-immutable-declarations).

## Definition 3. Node memory and clocks

A node word has tuple:

`[1, 20, bufferOwner, wordIndex, timestamp, value0, value1, value2, value3]`.

Only namespace 20 is used. Keys are indices 0,…,ceil(s/32)−1. Byte padding in
the final declared word is not hashed beyond s. The witness coordinator
uses zero padding, but hash correctness does not require that convention.

Every allocated buffer has its own clock domain, starting at 1, and initial
word timestamps 0. Each block visit increments its buffer clock once.
Active word visits require oldTimestamp<clock and preserve the complete
word value. A fresh globally unique owner prevents histories from being
confused across these separate clock domains. These clocks are not the
caller's EVM execution clock and do not advance it.

An inactive final memory slot sends and receives exactly the same tuple.
It neither reads an authenticated source word nor requires a declaration.
Its private value and timestamp therefore need not refer to a real word.

## Definition 4. Block matrices

The cursor has channel flag 10 and payload:

`[run, bufferOwner, byteSize, byteOffset, clock, ticket, digest[4], spongeLanes25]`.

Start initializes byteOffset 0, clock 1 and all 25 lanes 0. The four digest
limbs remain bound to the [request](#definition-2-request-allocation-and-response).

A full matrix absorbs 136 bytes into the first 17 sponge lanes, invokes the
actual distinguished `keccak_f` relation, advances the byte offset by 136,
and increments the clock. It authenticates five node words. Fixed
alignments 0,8,16 modulo 32 cover every possible full-block start for s≤532;
at most three full visits occur. No full 24 matrix is needed because a
fourth full block would require at least 544 bytes.

A final matrix handles the remaining 0,…,135 bytes at alignment 0,8,16 or 24.
Only word slots containing remaining bytes advance a memory history.
The actual `keccak_final` pure kernel masks unused bytes, inserts Ethereum
Keccak's 0x01/0x80 padding and calls the distinguished `keccak_f`. Even an
exact multiple of 136 requires this final padding block. The final matrix
compares the result to the [expected EVM digest](#definition-1-node-bytes-and-expected-digest)
and emits the response. Thus endClock=⌊s/136⌋+2.

Full physical inputs contain 85 scalars: metadata 10, old lanes 25, source
word limbs 20, old word timestamps 5, and new lanes 25. Final inputs contain 64
scalars, with only four new digest lanes in the final result slots. These
result slots are witness advice authenticated by the actual pure-call
receipt, not externally trusted hash values.

## Definition 5. Immutable declarations

Start emits demand:

`[5, 20, run, bufferOwner, ceil(s/32), 2⁶⁴−1]`.

`declare_node_1` through `declare_node_8` declare batches of sorted distinct
keys and close their final immutable word histories. Five-bit indices
suffice for the at-most 17 words. `declare_anchor_20` connects the declaration
cursor from 0 to the word limit and consumes the demand. There are no
extra declarations for inactive final slots. Node memory lives for the
whole surrounding program; there is no deallocation or owner reuse.

The service owns its allocated namespace 20 keys, hash continuations and
corresponding declaration chain. A surrounding trie implementation can
use the returned buffer owner and word histories, provided it extends and
closes those histories consistently instead of also closing them at the
standalone boundary used below.

## Definition 6. Executable witness coordinator

`src/programs/evm/node_hash.rs` exports `NodeHashJob`, the composable
`execute_open`/`execute_open_json`, and the standalone `execute`/`execute_json`.
Both execution types provide `report_json`. A JSON job has fields:

`{run,ticket,next_owner,bytes:[...],expected_digest:[limb0,limb1,limb2,limb3]}`.

The component tool accepts `CIRCUITS.json node-hash JOB.json` for a standalone
closure, or `CIRCUITS.json node-hash-open JOB.json` for hash frames with
explicit open memory and declaration endpoints. Both validate their stated
boundary before reporting it.

The bytes are a private preimage witness. The expected digest is a caller
claim; the coordinator does not derive or silently replace it. It packs
source words in the [node representation](#definition-1-node-bytes-and-expected-digest),
selects bounded full/final matrices and supplies current source timestamps.

To obtain result advice, the coordinator executes the actual `keccak_f` or
`keccak_final` kernel once. `Program.run_with` checks the matching target,
arguments and result arity and reuses those exact frames at the wrapper's
pure call. It neither generates duplicate compression witnesses nor trusts
a separate hash implementation for that receipt. Every produced local
matrix and native frame is validated.

### Definition 6a. Open hash boundary

`execute_open` returns `NodeHashOpenExecution`: actual hash/native frames and
`NodeHashOpenReport`. This path executes no declaration matrix. Its explicit
incoming boundary is the [request and allocator](#definition-2-request-allocation-and-response)
plus the initial namespace 20 word records. Its explicit outgoing boundary
is the hash response, advanced allocator, outstanding namespace 20
[declaration demand](#definition-5-immutable-declarations), and final touched
word records. `initial_boundary()` and `final_boundary()` materialize those
tuples; `validate(program)` checks all local/native frames and their complete
padded permutation balance against those endpoints. Changed memory values,
stale timestamps and mismatched demand fields therefore reject.

The initial and final word records are resource endpoints. They do not
assert that a declaration already exists. A readonly parser can consume the
hash response and current word record, advance the word timestamp, and pass
its updated resource endpoint to the next client. The node owner closes the
single declaration demand only after the last client, using the latest
word timestamps in the real declaration matrices. The hash does not fix
those final declaration timestamps. No client may also declare the same
node keys independently.

### Definition 6b. Standalone closure

`execute` calls [the open API](#definition-6a-open-hash-boundary), then adds
actual declaration batches and anchor at the hash's current word timestamps.
Its complete permutation check leaves only incoming request/allocator and
outgoing response/advanced allocator. All hash continuations, native
receipts, memory histories and the declaration demand close inside that
boundary. The existing standalone report and JSON shape are preserved;
`declared_memory` still contains the initial source records. Open reports
call this field `initial_memory` to make their pending ownership explicit.

Neither boundary authenticates an independent root input: the selected
preimage's binding is exactly the expected hash comparison, subject to the
surrounding cryptographic assumption.

### Definition 6c. Hashed header and full claim

The four production `trie_node_header_*` matrices consume all ten words of
the [hash completion](#definition-2-request-allocation-and-response), read
word 0 of that same owner and bind the RLP-computed encoded extent directly
to the completion size. Their physical inputs are the previous ten fields
plus four expected EVM digest limbs at positions 10–13. The resulting node
view is:

`[73, run, ticket, viewId, 0, size, nextClock, headerSize, payloadSize, isList, sourceKind, claim0, claim1, claim2, claim3]`.

For a hashed view, viewId is the buffer owner, sourceKind is literal 0 and
four-limb claim is the unchanged expected EVM digest. Readonly parsing advances the
same namespace 20 history. Carrying the full claim in both completion 11 and
header result 73 prevents reused request tickets from severing hash linkage.
The production header validates only outer RLP syntax and exact extent;
field count, compact paths and canonical node shape remain separate checks.
The [inline opener](Concrete-inline-nodes.md#definition-3-shared-node-view-result)
emits the same result shape with sourceKind 1 and a literal-byte claim.

## Definition 7. Costs and executed boundaries

The focused factory comprises 17 matrices: start, one declaration anchor,
eight declaration batch sizes, three full alignments and four finals. This
removes the obsolete allocation anchor and one component ID.

| Matrix | Witness words | Boolean rows |
| --- | ---: | ---: |
| `node_hash_start` | 13 | 322 |
| `node_hash_full_0/8/16` | 100 | 941 each |
| `node_hash_final_0/8/16/24` | 89 | 1822 each |
| `declare_anchor_20` | 5 | 0 |
| `declare_node_k`,1≤k≤8 | 11…57 | 139+98k |

The new nonzero-owner check adds 64 start rows. Digest byte/limb conversion
is a static permutation and leaves final row costs unchanged. Maximum
permutation tuple width is 52 words, from the full Keccak receipt.
`keccak_final` separately contributes its existing padding circuit and
actual distinguished permutation; those costs are not included in the
wrapper rows above. No baseline Boolean implementation of Keccak-f is
introduced.

Actual complete executions cover sizes 1,31,32,135,136,137,272,408 and 532.
They include all four final alignments and zero-remaining final padding.
Expected digests were independently computed from the original bytes.
Wrong digests and unconverted native-lane digest inputs reject in actual
final matrices. Owner 0 and wrap reject in both the host and actual start
matrix. Two runs reused the same ticket while receiving distinct global
owners; the combined allocator chain and complete permutation boundary
were checked together:78 actual component visits,19 native permutations,
and zero permutation residual. No proof or source-test suite is added.

Two additional actual compositions hash bytes 80 and c 22001, consume the
hash response in the production `trie_node_header_empty` or
`trie_node_header_short_list` matrix, then close the real declarations.
Word 0 advances from the hash timestamp 1 to the parser timestamp 2; declaration
closure uses 2. The final boundary contains the real channel flag 73 header result and
advanced global allocator, with no memory or demand residual. Closing the
declarations at the stale hash timestamp 1 rejects, as do changed open word
and demand endpoints. These compositions add no hash matrices or component
IDs; the outer-header costs belong to the separate parser. No trie shape
or traversal correctness follows from checking only an outer RLP header.

After adding full-claim linkage, the two compositions use the same run 800
and ticket 123 simultaneously with different expected digests and distinct
owners. Their correct combined boundary closes. Reexecuting the actual
headers with exchanged digest claims keeps every local matrix valid but
leaves unmatched completion 11 tuples, even when the claimed final 73 values
use those exchanged digests. This demonstrates that request-ticket reuse
cannot replace one owner's expected hash with another's.

The refinement still to prove states: under an owned globally fresh
allocator and full hash-claim boundary, every accepted response
identifies immutable bytes B of the reported size with Keccak256(B)=H;
the response preserves the requested (run,ticket,H), allocates exactly one
owner and closes its declared resource protocol. RLP canonicality, trie
traversal, root authentication and sparse-subtree composition are separate
work and are not implied by this standalone hash service.
