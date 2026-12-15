# Concrete inline node opening

## Definition 1. Inline reference bytes

An inline reference carries a complete RLP-encoded short list B of length s,
where1≤s≤31. Its first byte is0xc0+s−1, so the permitted prefix range is
0xc0,…,0xde. The payload is already present in the parent reference; it
needs no Keccak computation or immutable RAM buffer.

The request stores B left-aligned in a numeric EVM Word256 with four
least-significant-first64-bit limbs. The first byte is the most significant
byte of limb3. Bytes beyond s do not belong to the reference's encoded
extent. They may be ignored; the parent child-reference decoder normally
zeros them.

The opener checks only this outer short-list syntax and exact extent.
For example, prefix0xc0 and size1 open an empty list as syntax; this does not
establish a valid Ethereum trie-node shape. Fields, compact paths, child
reference forms and branch/leaf/extension constraints remain parser work.

## Definition 2. Request and fresh view ID

The request is:

`[75,run,ticket,inlineSize,payloadEVM0,payloadEVM1,payloadEVM2,payloadEVM3]`.

`trie_inline_header` has eight physical scalar inputs:

`[run,ticket,nextOwner,inlineSize,payloadEVM0,payloadEVM1,payloadEVM2,payloadEVM3]`.

It also consumes the shared global allocator `[27,nextOwner]` and emits
`[27,nextOwner+1]`. It requires0<nextOwner<2⁶⁴−1. The allocated nextOwner is
a fresh view ID only: there is no memory access, RAM materialization,
namespace20 declaration demand or per-byte component. The surrounding program
owns the single global allocator chain and forbids view ID reuse.

The request receives a canonical five-bit size computed from the private
size hint and checked against the prefix. Discarded private size bits do
not enter the message. Thus an actual wire size33 cannot match a matrix
whose private size happens to have low bits1; the message would contain1.
The complete request payload and exact encoded extent remain authenticated
by message matching.

## Definition 3. Shared node-view result

The result uses the same flag73 layout as a
[hashed outer header](Concrete-node-hash.md#definition-6c-hashed-header-and-full-claim):

`[73,run,ticket,viewId,0,size,nextClock,headerSize,payloadSize,isList,sourceKind,claim0,claim1,claim2,claim3]`.

The inline opener sets viewId=allocated nextOwner, base0, size=s,
nextClock1, headerSize1, payloadSize=s−1, isList1 and sourceKind1.
The four claim limbs are the literal source word in little-endian byte
carriers: claim0 contains bytes0,…,7 with byte0 in its least-significant
byte; claim3 contains bytes24,…,31. Static byte reversal within each EVM
limb plus reversal of limb order performs this conversion. Claim padding
past s is preserved and has no encoded-byte meaning.

For sourceKind0, claim4 instead means an EVM digest and bytes belong to the
matched namespace20 buffer. For sourceKind1, claim4 itself supplies the
literal bytes and no namespace20 buffer exists. The parser must retain
sourceKind and claim4 unchanged until its typed node summary binds them.
A fresh view ID alone cannot substitute for that full source claim.
No uniqueness assumption on request tickets is needed for this linkage.

## Definition 4. Finite implementation

The prefix's top three bits must be110, and its low five bits must differ
from31. These conditions select exactly0xc0,…,0xde. Five-bit arithmetic
checks size=(prefix low five bits)+1 and computes payloadSize=size−1.
The request uses the canonical five-bit size extended with zeros, so high
wire size bits cannot evade these constraints.

Only the global allocator uses64-bit increment and nonzero/overflow checks.
Literal byte conversion is fixed wiring. There is one physical matrix,
no loop, no pure compression call and no independent read/write component.

## Definition 5. Costs and actual executions

`trieInlineHeaderWorkers` exports exactly `trie_inline_header`.
It uses11 witness words,148 Boolean rows and509 Boolean terms, with two
sends and two receives. Its largest tuple has15 words; the surrounding
node/hash library's maximum remains52 from the full Keccak receipt.

Actual executions cover the minimum one-byte list, c22001, a maximum31-byte
short list, and a short list with nonzero bytes past its encoded extent.
The complete request/result/global allocator boundary closes, and the four
stored visits form one allocator chain300→304. Further exact ports cover
the last allocatable ID2⁶⁴−2 and unused high private size bits. Bad prefixes,
wrong extents, zero/wrapped allocation and a noncanonical wide wire size
reject. SourceKind0 cannot replace the emitted literal SourceKind1 result.
No semantic oracle, source-test suite or proof is added.

The refinement still to prove states: given an owned fresh global allocator,
an accepted result identifies exactly the request's first s bytes as an
inline short-list view with the stated extent and literal claim, allocates
one view ID and leaves the allocator advanced once. Canonical trie-node
fields and sparse paired traversal are separate obligations.
