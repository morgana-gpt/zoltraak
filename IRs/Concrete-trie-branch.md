# Authenticated branch-node parser

This parser checks the fields of one Ethereum state/storage trie branch node.
It starts from an authenticated outer header and a byte source, decodes the
sixteen child references, checks the empty seventeenth field and returns a
branch summary. It caches decoded references for the paired traversal. It does
not open child nodes or relate old and new subtrees.

## Definition 1. Byte source and authenticated ready message

A byte source has a globally fresh view ID, an encoded size and a source kind.
Source kind 0 means immutable namespace 20 bytes owned by the view ID; the
four-word claim is their EVM low-limb-first Keccak digest. Source kind 1 means
literal inline bytes of size at most 31; the four claim carriers contain those
bytes in little-endian order, with the first byte low in the first carrier.
Literal bytes require no namespace 20 allocation. Claim padding is preserved
but ignored outside the encoded extent.

The authenticated ready message is
(73, run, ticket, viewId, 0, size, nextClock, headerSize, payloadSize,
isList, sourceKind, claim₀, claim₁, claim₂, claim₃).
The opening/header service authenticates its claim, exact size, canonical
outer RLP header and byte source. This parser consumes only base zero and
isList = 1. Size is at most 532; headerSize is 1, 2 or 3 and
headerSize+payloadSize = size. A branch needs at least seventeen payload bytes.
A literal source additionally has size ≤ 31. The ready message is a once-only
capability for parsing that fresh view; unrelated components must not forge it.

## Definition 2. Branch fields and reference values

The payload of a secure-key branch is sixteen child-reference fields, indexed
0 through 15, followed by one empty RLP string byte 0x80. A reference is empty,
a 32-byte digest, or an inline encoded node of at most 31 bytes. At least two
of the sixteen references must be nonempty.

Each reference uses the existing
[child-reference decoder](Concrete-trie.md#definition-6-child-reference-outer-decoder).
Its seven results are (consumed, kind, inlineSize, payload₀,…,payload₃):

| Kind | Encoded form | Payload | inlineSize |
|---|---|---|---:|
| 0 | Byte 0x80 | Zero | 0 |
| 1 | 0xa0 followed by 32 digest bytes | EVM low-limb-first digest | 0 |
| 2 | An RLP list with total size 1…31 | Complete encoded list, left-aligned in an EVM word | Its total size |

The pure decoder checks the outer reference form and available extent.
Canonical contents of an inline child, hashed-child minimum size, child
shape and branch depth remain traversal/opening obligations. This parser's
nonempty count uses kind ≠ 0, not a test of digest or payload bits.

## Definition 3. Parser cursor and transition

The fourteen-word branch cursor is
(74, run, ticket, viewId, size, clock, position, fieldIndex, liveCount,
sourceKind, claim₀, claim₁, claim₂, claim₃).
Position is the byte offset of the next field, fieldIndex counts completed
child fields and liveCount counts completed nonempty references.

`trie_branch_begin` consumes the
[ready message](#definition-1-byte-source-and-authenticated-ready-message),
starts position at headerSize, fieldIndex and liveCount at zero, and keeps
nextClock as the cursor clock. It preserves the view, run, ticket, source kind
and all claim carriers. It makes no memory access or clock increment.

A field transition requires fieldIndex < 16 and position < size. It supplies
size−position and the next encoded bytes to the
[reference decoder](#definition-2-branch-fields-and-reference-values), whose
actual pure-call receipt binds all seven private result hints. If its result
is (c,k,…), the new cursor has position+c, fieldIndex+1,
liveCount+[k≠0] and clock+1. It checks position+c ≤ size, liveCount ≤ fieldIndex,
canonical cursor bounds and no clock overflow.

Size/position use ten-bit arithmetic, and fieldIndex/liveCount use five bits.
Their resource receive ports bind zero-extended canonical words. Thus private
upper bits do not create alternate wire encodings. Decoder hints are bound
as complete words by the actual pure-call receipt, even when local arithmetic
needs only their narrow low bits. A body binds its literal source kind.

## Definition 4. Buffer and literal field implementations

The 32 `trie_branch_field_buffer_A` bodies, A = 0…31, require
position mod 32 = A. They wire the next 33 bytes statically from two supplied
little-endian source words. There is no variable bulk byte shift. Word zero
is always read; word one is active exactly when A+consumed > 32.

An active read consumes the namespace 20 record at its previous timestamp and
emits the identical value at the cursor clock, requiring oldTimestamp < clock.
Both words of a crossing reference use that same clock. The next cursor uses
clock+1. An inactive word-one port sends and receives the exact same record,
including its previous timestamp and private value. It therefore cancels
without reading, declaring or constraining an out-of-range source cell.
The inactive timestamp may be the maximum scalar value.

`trie_branch_field_literal` uses the
[literal claim](#definition-1-byte-source-and-authenticated-ready-message)
directly. A bounded selector obtains the next window from its single 32-byte
claim; there are no source-memory records or source timestamps. The available
extent is at most 31, so a 33-byte hash reference cannot be admitted. The same
pure decoder checks short inline and empty references.

## Definition 5. Inline reference-cache endpoints

Each [field transition](#definition-3-parser-cursor-and-transition) owns one
readonly cache history keyed by (viewId, fieldIndex). Its ten-word record is
(78, viewId, fieldIndex, timestamp, referenceKind, inlineSize,
payload₀, payload₁, payload₂, payload₃).

The kind, inline size and payload are the complete six decoder result
words after consumed; the actual pure receipt enforces their canonical
values. The tuple carries those full words directly, without metadata packing
or a generic four-carrier memory wrapper.

The field body sends the initial record at timestamp zero and receives the
final record at one private closing timestamp, with identical kind, inline
size and payload. A closing timestamp of zero closes an unused history
directly. Later traversal clients read this one typed record, preserve its
values, require strict timestamp progress and close the actual history at
the promised endpoint. A nonzero endpoint cannot close without those visits.
There is one timestamp for all reference data by construction. A complete
branch declares sixteen histories using sixteen cache sends and sixteen
cache receives; future traversal needs one cache access per child reference.

No standalone cache-declaration component or per-field marker channel is added.
Fresh view IDs and the cursor's strict field counter give one declaration per
key. This lifetime argument requires the caller's globally fresh view-ID
allocation and once-only ready message, plus ownership of every possible
channel flag 78 record for that view. The seventeenth field has no cache record.

## Definition 6. Finish and typed summary

The buffer and literal finish bodies require fieldIndex = 16, 2 ≤ liveCount ≤ 16
and position+1 = size. They read the actual byte at position and require 0x80.
The buffer body authenticates one namespace 20 source word and uses a narrow
byte selector; the literal body selects from its claim. Both advance the clock
once and reject overflow; the buffer read also requires oldTimestamp < clock.

The nineteen-word summary is
(76, run, ticket, viewId, size, nextClock, sourceKind, nodeKind,
pathLength, path₀, path₁, path₂, path₃, valueOffset, valueLength,
claim₀, claim₁, claim₂, claim₃).
For a branch, nodeKind = 1 and pathLength, path₀…path₃, valueOffset and
valueLength are all zero. The original source kind and claim are preserved.
This summary certifies the exact local branch shape of
[Definition 2](#definition-2-branch-fields-and-reference-values), subject to
its stated child/traversal obligations.

Starting at ready clock C, a complete parse emits its summary at C+17:
sixteen field transitions and one finish transition. Every active source read
preserves its value. The inline cache declarations have their own
[whole-program endpoints](#definition-5-inline-reference-cache-endpoints),
rather than pretending to be reads at the parser's current clock.

## Definition 7. Physical input interfaces and factory

`trieBranchWorkers` returns 36 bodies: one begin, 32 buffer-field alignments,
one literal field, one buffer finish and one literal finish.

The begin's twelve physical inputs are
(run,ticket,viewId,size,clock,headerSize,payloadSize,sourceKind,four-limb claim).

All field/finish bodies begin with thirteen cursor-payload inputs:
(run,ticket,viewId,size,clock,position,fieldIndex,liveCount,reserved,four-limb claim).
Slot 8 is reserved: each body consumes its literal source kind 0 or 1 instead
of trusting that private slot. The remaining physical inputs are:

| Body | Additional inputs | Total |
|---|---|---:|
| `trie_branch_field_buffer_A` | word 0 four little-endian limbs, word 1 four little-endian limbs, oldTS 0, oldTS 1, decoder results 7, cache closing timestamp | 31 |
| `trie_branch_field_literal` | decoder results 7, cache closing timestamp | 21 |
| `trie_branch_finish_buffer` | source word four little-endian limbs, old timestamp | 18 |
| `trie_branch_finish_literal` | None | 13 |

The child decoder is called by name, `trie_child_reference_decode`, with
(available, five LE carriers) and the seven results of
[Definition 2](#definition-2-branch-fields-and-reference-values). The field
body's caller must supply those result hints, and complete composition must
close the actual decoder receipt. Matrix validation alone is insufficient to
accept arbitrary unmatched hints. The largest field call/ready tuple is
fifteen words; the summary is nineteen words.

## Definition 8. Refinement and ownership obligations

The intended later proof connects a complete parse to the actual authenticated
bytes: they are one exact seventeen-field branch, the first sixteen cached
references are its decoded references and at least two are nonempty. An
inductive cursor invariant states position = headerSize+Σ consumed field sizes,
fieldIndex equals the number of decoded fields, and liveCount equals the
number of their nonempty kinds. The final extent/byte checks exclude missing,
extra or nonempty terminal fields. The run, ticket, view, source and claim are
invariant throughout.

The finite matrices, actual call receipts and resource ports are implemented;
these mathematical refinement proofs remain deferred. Complete soundness
also needs the authenticated ready/source boundary, source-history closure,
fresh view allocation, channel flag 78 history ownership and pure component-ID ownership.
Old/new trie correspondence and recursive child validation are separate work.

## Measured cost and focused execution evidence

| Body | IDs | Boolean rows each | Boolean terms each | Witness words |
|---|---:|---:|---:|---:|
| Begin | 1 | 51 | 196 | 13 |
| Buffer field | 32 | 347…357 | 1,779…1,901 | 36 |
| Literal field | 1 | 1,414 | 10,350 | 42 |
| Buffer finish | 1 | 429 | 2,238 | 24 |
| Literal finish | 1 | 359 | 1,768 | 18 |

The 36 new definitions total 13,566 Boolean rows and 74,524 terms. Every field
also executes the existing shared child-reference decoder, 737 rows and 2,651
terms. A complete parse uses eighteen parser visits and sixteen decoder visits.
No native accelerator is involved. Witness words are the complete per-visit
compiler allocation.

The buffer fields use static byte wiring. Literal selection retains one
256-bit variable window in its single physical body; that cost is explicit
and remains an efficiency-review item. Each field uses one cache send and
one cache receive. Finish selects only eight bits using
trimmed high-to-low windows. No nonce/child-kind/alignment Cartesian family or
separate cache read/write component is assumed.

Temporary execution started from the authenticated-ready/source-history
boundary for actual independently constructed RLP branches. The claim digest
matches the fixture bytes; upstream Keccak/opening verification is outside
these parser-only executions. Thirty-two buffer fixtures exercise every
alignment, one literal fixture exercises raw LE claim bytes with unrelated
padding, and the 532-byte fixture exercises all sixteen hash children and a
three-byte outer header. All 34 complete branches pass actual matrices and
matched decoder receipts: 1,156 visits, zero residuals. Their inline cache
histories close with timestamp zero, with no cache readers.

Eighteen rejection cases cover malformed arity, nonempty terminal field,
one live child, invalid/oversized references, insufficient extent, bad source
timestamps, wrong alignment, clock overflow, and altered hint/cache endpoint
boundaries. Inactive second-word visits use unrelated private values and a
maximum timestamp, and cancel exactly. Incorrect private decoder hints leave
unmatched pure receipts; a nonzero cache endpoint without readers leaves
unmatched histories.

Artifacts are `/tmp/evm-trie-branch-workers.json` (new bodies only),
`/tmp/evm-trie-branch-linked.json` (plus the shared decoder),
`/tmp/evm-trie-branch-costs.csv`, `/tmp/evm-trie-branch-report.json` and
`/tmp/evm-trie-branch-frames.json`. No source tests or proofs are added.
