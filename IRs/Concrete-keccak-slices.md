# Keccak over declared byte slices

The slice engine is a resource implementation shared by memory hashing and
code authentication. It reads declared big-endian words, absorbs 136-byte
blocks and returns a 256-bit digest. Keccak-f remains the distinguished
backend component. The engine contains byte wiring, scalar bookkeeping,
source-history ports and actual accelerator receipts; it does not expand the
permutation into a Boolean circuit or copy the source into a service buffer.

## Definition 1. Byte slice

A byte slice is (namespace, owner, address, size). Namespace 0 is frame RAM,
2 immutable input and 5 immutable raw code. A nonempty slice has a 64-bit byte
address and size with address + size < 2⁶⁴. It does not have a 26-bit EVM RAM
limit: input and code requests can cover the full admitted 64-bit domain.
An empty slice reads no resource, so its address has no access effect. Its
source namespace/owner still identify the returned completion.

A [memory-history word](Concrete-resources.md#memory-history) has 32 bytes.
The byte at address x is byte x mod 32 of word floor(x/32), in big-endian
order. Four scalar limbs encode the word low limb first. Every active source
word index fits 59 bits. Caller ownership must keep source values unchanged
until completion: RAM callers suspend their writes, while input/code are
immutable. The engine advances read timestamps without changing values.

## Definition 2. Hash request and completion

A request is the channel flag 32 tuple
(32, run, ticket, clock, namespace, owner, address, size).
The tuple (run,ticket,namespace,owner) identifies one outstanding request.
The caller must prevent ambiguous repeated requests with that same tuple and
reserve every request/completion payload it can emit. Address and size are
not repeated in completion; jobs for the same source owner therefore still
need unique tickets. This is a composition obligation, not a runtime permission
primitive. Different source owners may share run/ticket without exchanging
their completions.

A completion is the channel flag 34 tuple
(34, run, ticket, end clock, digest₀, digest₁, digest₂, digest₃, namespace, owner).
The four limbs form the EVM 256-bit Keccak digest, low limb first. They are
not four native little-endian Keccak lanes. If the native final result is
(lane₀, lane₁, lane₂, lane₃), digest limb i is byteSwap(lane₃₋ᵢ).

`keccak_slice_begin_empty` requires size zero and emits the canonical
Keccak(empty) digest immediately at the incoming clock. It performs no
source access and invokes no accelerator. It still preserves the original
namespace and owner in completion. Every final component carries the same two
fields from its unchanged cursor. `keccak_slice_begin` requires
positive size, a supported namespace, the checked 65-bit endpoint and
positive resource clock. It starts the zero sponge state at the same clock.
Requests additionally need enough remaining clock capacity for their block
visits. No accepted visit may wrap the resource clock.

## Definition 3. Sponge cursor

The private channel flag 33 cursor is
(33, run, ticket, clock, namespace, owner, address, remaining, 25 sponge lanes).
It has 33 words including its flag. Native lane x + 5y holds Keccak A[x,y].
The first seventeen lanes form the 136-byte rate and the other eight lanes
the capacity. The initial lanes are zero.

Address and remaining describe the unprocessed suffix. Their endpoint stays
fixed through full-block visits. The engine exclusively owns channel flag 33 and
all its possible payloads; another component must not forge a cursor. The
cursor invariant supplies namespace, source-range and initial-sponge facts
without repeating their checks in each full-block component.

## Definition 4. Full-block visit

There are 32 `keccak_slice_full_a` components, one for each byte offset a
between 0 and 31. A visit checks address mod 32 = a and remaining ≥ 136.
It reads five source words for a ≤ 24 or six for a ≥ 25. Each old timestamp
must precede the current clock. The words have distinct indices in the visit.

The seventeen rate lanes are the next 136 bytes, each consecutive group of
eight bytes interpreted little-endian. All byte extraction/permutation is
fixed wiring in one alignment component. The visit XORs those lanes into
the rate, preserves the capacity, and makes an actual 25-to-25 `keccak_f`
call. Its receipt binds every expected result lane to that distinguished
component. The outgoing cursor advances address by 136 and clock by one,
and subtracts 136 from remaining. Alignment therefore advances by eight
modulo 32. All reads preserve the source values.

The fixed endpoint and remaining bound guarantee that every active index
addition fits its source domain. There is no variable barrel shift in the
full-block loop, no instruction interpreter and no separate RAM-read visit.

## Definition 5. Final-block visit

A final data visit has 1 ≤ remaining ≤ 135. Four components specialize source
byte offsets 0, 8, 16 and 24: `keccak_slice_final_aligned` and
`keccak_slice_final_aligned_8`, `_16`, `_24`. Their lanes are fixed wiring.
The generic `keccak_slice_final_unaligned` handles the other byte offsets,
whose low three bits are nonzero, using bounded word windows. These cases
are disjoint. All source addresses and remaining counts retain the cursor
carriers; the smaller final-length bound is checked locally.

For source offset a and final size r, word i is active exactly when
32i < a+r. Up to five words are active in a fixed lane-aligned case and six
in the generic case. An inactive port sends and receives exactly the same
record, selecting only its outgoing timestamp. No declaration is needed for
an unused out-of-range word. Bytes outside the declared slice are ignored
by the actual padding callee, including unused bytes in a partial last word.

A final visit calls the existing `keccak_final` component with 25 state lanes,
17 data lanes and the final byte count. Its checked padding is Keccak's
suffix 0x01 and terminal byte 0x80, including both bits in the last byte when
r = 135. The callee invokes the distinguished permutation and returns only
four digest lanes. The slice visit converts their byte/limb order and emits
completion at clock + 1.

An exact multiple of 136 still needs a padding permutation.
`keccak_slice_final_empty` consumes a zero-remaining cursor, supplies seventeen
zero data lanes to the actual final callee, and reads no source words. This
is distinct from the empty-request shortcut: its sponge can already contain
absorbed full blocks. It avoids the generic shift on an empty final suffix.

## Definition 6. Visit bounds and costs

For a positive size L let f = floor(L/136). Completion clock is initial
clock + f + 1. There are f+2 resource visits: one begin, f full blocks and one
final. The f full visits each invoke Keccak-f; the final invokes the padding
wrapper and one more Keccak-f. Including those accelerator visits gives
2f+4 component visits. Empty requests need one begin visit and preserve the
clock. These counts exclude caller, declarations and completion consumption.

There are forty added physical IDs: two begin, thirty-two full and six final
components. They reuse the existing padding and distinguished permutation IDs.
The longest receipt remains 52 words, so this engine does not enlarge the
existing rounded 64-word bus axis.

| Component | Boolean rows | Witness words | Active source words |
|---|---:|---:|---:|
| Empty begin | 64 | 7 | 0 |
| Nonempty begin | 385 | 13 | 0 |
| Full byte offset 0–24 | 745 | 94 | 5 |
| Full byte offset 25–31 | 868 | 101 | 6 |
| Empty final suffix | 189 | 38 | 0 |
| Fixed final offset 0 | 1,089 | 78 | At most 5 |
| Fixed final offset 8 | 1,098 | 78 | At most 5 |
| Fixed final offset 16 | 1,097 | 78 | At most 5 |
| Fixed final offset 24 | 1,099 | 78 | At most 5 |
| Generic final offset | 7,522 | 184 | At most 6 |

These are caller rows. The final padding wrapper adds 1,666 rows and a
native permutation visit. Keccak-f's separate native relation has no
Boolean-permutation row count here; it is not free. The generic boundary
window is **probably worth further improvement**, but it is paid once per
request, with no occurrence on lane-aligned code hashing or full bulk blocks.

## Definition 7. Witness input layout

Full-block physical input words 0–31 are the cursor payload without channel flag 33.
Words 32–55 are six complete source words, low limb first; 56–61 are their old
timestamps; 62–86 are the 25 actual permutation-result lanes. Five-word
alignment components prune the sixth source slot.

Final components use the same cursor/source/timestamp positions, followed
by four native digest lanes at 62–65, for 66 inputs. Final-empty prunes every
source slot. Begin components take the seven request fields without channel flag 32.
Unused physical inputs are pruned by the compiler. Accelerator results are
bound by call receipts; supplying a private expected digest is insufficient.

## Refinement statement and remaining boundary

The statement to prove is: from a well-formed owned request, a stable source
snapshot, its declared initial/final histories and valid distinguished
Keccak relations, an accepted complete slice trace returns Keccak of exactly
the selected byte sequence, preserves source values and unrelated resources,
and satisfies the clock and visit bounds above. Conversely such a request
with adequate clock capacity has a finite implementation trace. This layer
requires no collision assumption to compute the hash; authenticated-root
arguments can separately use equality/collision reasoning about the result.

Lean builds the finite components. Actual executions cover all 32 starting byte
alignments at lengths 0, 1, 31, 32, 135, 136, 137 and 272, checking byte-hash
references, local matrices, native receipts and the exact outer permutation
boundary. Empty and abc reference digests check the conversion separately.
Malformed namespace, endpoint overflow, zero clock and empty requests through
the nonempty begin are rejected. Parent integration also exercises RAM/input
sources, high byte addresses and complete EVM request/hash/resume paths.
These executions do not replace the general refinement theorem; no proof or
example/test theorem is added before efficiency review.

Callers must bind their source declarations and consume completion correctly.
Code loading must authenticate raw bytes/handles and their requested digest;
EVM memory hashing must bind arguments and immediate gas/memory charges.
Those clients are separate implementations around this service.
