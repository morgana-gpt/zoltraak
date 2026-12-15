# Concrete bounded node hash

## Definition 1. Node bytes and expected digest

A node buffer is an immutable byte string B of length s, where 1≤s≤532.
This service checks Keccak256(B)=H. It does not parse RLP, establish a
trie path, or authenticate a root. A caller supplies the expected digest H
from its own authenticated boundary. No hash oracle is assumed.

The expected digest is a numeric EVM Word256 with four64-bit limbs in
least-significant-first order. If the conventional digest bytes are
h₀,…,h₃₁, digest limb0 is the big-endian integer h₂₄…h₃₁ and limb3 is
h₀…h₇. The Keccak native relation returns little-endian digest lanes in byte
order; the final matrix reverses both bytes in each lane and the four lanes
before comparing with H. This is a static wire permutation and introduces
no variable byte-selection circuit.

[Node memory](#definition-3-node-memory-and-clocks) instead stores the bytes
little-endian within each word: byte j is in limb⌊j/8⌋ at bit8(j mod8).
These two distinct representations are deliberate.

## Definition 2. Request, allocation and response

The external request is:

`[12,run,ticket,digest0,digest1,digest2,digest3]`.

The successful response is:

`[11,run,ticket,bufferOwner,byteSize,endClock]`.

The service also consumes `[27,nextOwner]` and emits `[27,nextOwner+1]`.
This is the same global allocator used for EVM frames and code handles,
without a run field. It requires 0<nextOwner<2⁶⁴−1. Owner0 is reserved and
increment cannot wrap. The allocated bufferOwner is nextOwner.

Memory tuples omit run, so a per-run allocator would let two runs declare
conflicting histories under the same buffer owner. There is no per-run
node allocator or `node_allocator_anchor` anymore. The environment supplies
one globally owned allocator chain; independent runs may not initialize it
separately. This shared chain, rather than the run label, guarantees fresh
node identities. The caller supplies unique (run,ticket) requests while they
can be outstanding. The same ticket in distinct runs is permitted.

The physical `node_hash_start` input layout remains eight scalars:

`[run,nextOwner,ticket,byteSize,digest0,digest1,digest2,digest3]`.

Start checks the size and allocator bounds, allocates once, emits the
[hash cursor](#definition-4-block-matrices), and emits an immutable
[declaration demand](#definition-5-immutable-declarations).

## Definition 3. Node memory and clocks

A node word has tuple:

`[1,20,bufferOwner,wordIndex,timestamp,value0,value1,value2,value3]`.

Only namespace20 is used. Keys are indices0,…,ceil(s/32)−1. Byte padding in
the final declared word is not hashed beyond s. The witness coordinator
uses zero padding, but hash correctness does not require that convention.

Every allocated buffer has its own clock domain, starting at1, and initial
word timestamps0. Each block visit increments its buffer clock once.
Active word visits require oldTimestamp<clock and preserve the complete
word value. A fresh globally unique owner prevents histories from being
confused across these separate clock domains. These clocks are not the
caller's EVM execution clock and do not advance it.

An inactive final memory slot sends and receives exactly the same tuple.
It neither reads an authenticated source word nor requires a declaration.
Its private value and timestamp therefore need not refer to a real word.

## Definition 4. Block matrices

The cursor has flag10 and payload:

`[run,bufferOwner,byteSize,byteOffset,clock,ticket,digest4,spongeLanes25]`.

Start initializes byteOffset0, clock1 and all25 lanes0. The four digest
limbs remain bound to the [request](#definition-2-request-allocation-and-response).

A full matrix absorbs136 bytes into the first17 sponge lanes, invokes the
actual distinguished `keccak_f` relation, advances the byte offset by136,
and increments the clock. It authenticates five node words. Fixed
alignments0,8,16 modulo32 cover every possible full-block start for s≤532;
at most three full visits occur. No full24 matrix is needed because a
fourth full block would require at least544 bytes.

A final matrix handles the remaining0,…,135 bytes at alignment0,8,16 or24.
Only word slots containing remaining bytes advance a memory history.
The actual `keccak_final` pure kernel masks unused bytes, inserts Ethereum
Keccak's0x01/0x80 padding and calls the distinguished `keccak_f`. Even an
exact multiple of136 requires this final padding block. The final matrix
compares the result to the [expected EVM digest](#definition-1-node-bytes-and-expected-digest)
and emits the response. Thus endClock=⌊s/136⌋+2.

Full physical inputs contain85 scalars: metadata10, old lanes25, source
word limbs20, old word timestamps5, and new lanes25. Final inputs contain64
scalars, with only four new digest lanes in the final result slots. These
result slots are witness advice authenticated by the actual pure-call
receipt, not externally trusted hash values.

## Definition 5. Immutable declarations

Start emits demand:

`[5,20,run,bufferOwner,ceil(s/32),2⁶⁴−1]`.

`declare_node_1` through `declare_node_8` declare batches of sorted distinct
keys and close their final immutable word histories. Five-bit indices
suffice for the at-most17 words. `declare_anchor_20` connects the declaration
cursor from0 to the word limit and consumes the demand. There are no
extra declarations for inactive final slots. Node memory lives for the
whole surrounding program; there is no deallocation or owner reuse.

The service owns its allocated namespace20 keys, hash continuations and
corresponding declaration chain. A surrounding trie implementation can
use the returned buffer owner and word histories, provided it extends and
closes those histories consistently instead of also closing them at the
standalone boundary used below.

## Definition 6. Executable witness coordinator

`src/programs/evm/node_hash.rs` exports `NodeHashJob`, `execute`,
`execute_json` and `NodeHashExecution::report_json`. A JSON job has fields:

`{run,ticket,next_owner,bytes:[...],expected_digest:[limb0,limb1,limb2,limb3]}`.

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

The standalone coordinator then executes the actual declaration batches
and anchor. Its complete permutation check leaves only the incoming
[request and global allocator](#definition-2-request-allocation-and-response)
and the outgoing response and advanced allocator. Hash continuations,
all native receipts, memory histories and declaration demand close inside
that boundary. The report exposes initial/final words, response, allocator
chain and physical component visits. Those bytes and declarations are not
a separate authenticated root input: their binding is exactly the expected
hash comparison, subject to the surrounding cryptographic assumption.

## Definition 7. Costs and executed boundaries

The focused factory comprises17 matrices: start, one declaration anchor,
eight declaration batch sizes, three full alignments and four finals. This
removes the obsolete allocation anchor and one component ID.

| Matrix | Witness words | Boolean rows |
| --- | ---: | ---: |
| `node_hash_start` | 13 | 322 |
| `node_hash_full_0/8/16` | 100 | 941 each |
| `node_hash_final_0/8/16/24` | 89 | 1822 each |
| `declare_anchor_20` | 5 | 0 |
| `declare_node_k`,1≤k≤8 | 11…57 | 139+98k |

The new nonzero-owner check adds64 start rows. Digest byte/limb conversion
is a static permutation and leaves final row costs unchanged. Maximum
permutation tuple width is52 words, from the full Keccak receipt.
`keccak_final` separately contributes its existing padding circuit and
actual distinguished permutation; those costs are not included in the
wrapper rows above. No baseline Boolean implementation of Keccak-f is
introduced.

Actual complete executions cover sizes1,31,32,135,136,137,272,408 and532.
They include all four final alignments and zero-remaining final padding.
Expected digests were independently computed from the original bytes.
Wrong digests and unconverted native-lane digest inputs reject in actual
final matrices. Owner0 and wrap reject in both the host and actual start
matrix. Two runs reused the same ticket while receiving distinct global
owners; the combined allocator chain and complete permutation boundary
were checked together:78 actual component visits,19 native permutations,
and zero permutation residual. No proof or source-test suite is added.

The refinement still to prove states: under an owned globally fresh
allocator and unique caller ticket boundary, every accepted response
identifies immutable bytes B of the reported size with Keccak256(B)=H;
the response preserves the requested (run,ticket), allocates exactly one
owner and closes its declared resource protocol. RLP canonicality, trie
traversal, root authentication and sparse-subtree composition are separate
work and are not implied by this standalone hash service.
