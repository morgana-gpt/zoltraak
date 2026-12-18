# Direct memory opcodes and copy resource protocol

## Execution record

An execution-control record is `[2, dispatch, run, clock, frame, code, pc,
hot, code_size]`. The hot word packs remaining gas in bits 0–31, stack height
in bits 32–42, and paid memory extent in bits 43–63. A memory opcode subtracts
its base gas immediately. Its checked packed subtraction cannot borrow from
stack height to fund gas, or from paid extent to satisfy a stack underflow.

MLOAD consumes the offset and replaces that stack cell with the loaded word.
MSTORE and MSTORE8 authenticate both stack cells before consuming them.
Stack height is checked against 1024. Successful growth calls
`memory_grow_one` or `memory_expand` with explicit logical arguments and gas
results. Within-paid execution has no charging-call receipt. General growth
still uses the exact helper cost described in the memory/copy helper spec.

## Memory-opcode conformations

MLOAD and MSTORE each have an aligned conformation and four checked nonzero
byte windows q ∈ {0,1,2,3}. Each window checks offset mod 32 = 8q + r with
r < 8. All eight within-limb byte positions use the same variable mask.
MSTORE8 has four checked windows and directly positions its low input byte.
Each alignment case has within-paid, one-word growth and general growth
paths: 15 MLOAD, 15 MSTORE, and 12 MSTORE8 bodies, for 42 source bodies.

| Opcode case | RAM keys | History records per side | Other records per side |
| --- | --- | --- | --- |
| MLOAD aligned | 1 | 1 RAM, 1 stack, 1 code | 1 execution control |
| MLOAD unaligned | 2 | 2 RAM, 1 stack, 1 code | 1 execution control |
| MSTORE aligned | 1 | 1 RAM, 2 stack, 1 code | 1 execution control |
| MSTORE unaligned | 2 | 2 RAM, 2 stack, 1 code | 1 execution control |
| MSTORE8 | 1 | 1 RAM, 2 stack, 1 code | 1 execution control |

Every touched history record advances from a strictly smaller timestamp to
the current opcode clock. Adjacent RAM words are distinct. MSTORE computes
one shared word rotation and replaces only the two partial boundary limbs;
complete limbs are direct views. MSTORE8 uses one mask and a field product
to position its eight-bit value, without a 256-bit barrel-shift circuit.

These choices exchange more source conformations for fewer per-visit
whole-limb mux words. They are an implementation tradeoff, not a measured
claim that this layout wins for every visit distribution.

## History record and alias

A history record is `[1, namespace, owner, word_index, timestamp, limb0,
limb1, limb2, limb3]`. Namespace 0 is RAM, 2 is an immutable input slice, and
5 is code. The copy engine checks that its source namespace belongs to this
set. The target is always RAM.

A target **aliases** a source exactly when the source namespace is zero,
its owner equals the target owner, and its word index equals the target
index. Equality is checked on complete 64-bit coordinates. An aliased copy
updates one coalesced source/target record. It does not keep a separate old
target advice value or an identically cancelling target record pair.

For a nonzero source prefix, the second source is active exactly when
source byte offset + valid byte count > 32. An inactive second source record
is an identical receive/send pair. It requires no timestamp advance and
contributes zero to the resource multiset. An active source record always
has a strictly earlier old timestamp.

## Full-word and partial-copy bodies

The full-word engine has two aligned alias cases and four nonzero windows
with three alias cases each: 14 bodies. It copies one complete target word
per visit. Cursor indices advance or retreat according to the direction
bit. Index wrap is permitted only after the final word, when the cursor will
be completed and the wrapped index is never accessed.

Partial copies have four zero-source target windows, 16 separate-source
windows, 16 first-source alias windows and 10 second-source alias windows:
46 bodies. The six omitted second-alias windows are unreachable. Such an
alias requires source offset + valid > 32, while valid ≤ count ≤ 32 − target
offset; therefore source offset > target offset. A smaller public source
limb window than target limb window cannot satisfy that inequality.

| Body case | Active distinct history keys | Issued history records per side |
| --- | --- | --- |
| Full aligned separate | 2 | 2 |
| Full aligned first alias | 1 | 1 |
| Full unaligned separate | 3 | 3 |
| Full unaligned first/second alias | 2 | 2 |
| Partial zero fill | 1 | 1 |
| Partial separate | 2 or 3 | 3, including an inactive second pair when needed |
| Partial first alias | 1 or 2 | 2, including an inactive second pair when needed |
| Partial second alias | 2 | 2 |

Each word or partial body also consumes one cursor/request and sends one
next cursor or completion. All active histories in a visit use the same
clock. Partial zero fill constructs no source window, source shifts or
source advice words. All byte-copy arithmetic is inline; no receipt
duplicates the caller's short pure-fragment frame.

## Copy messages

The shared `CopyProtocol` constructors define the following exact layouts.
The initial number is the channel; each following item is one 64-bit word.

| Channel | Payload after channel |
| --- | --- |
| 3, full-word cursor | run, clock, source owner, source word index, target owner, packed fields, subjob ticket |
| 6, completion | run, ticket, completion clock |
| 7, saved execution control | run, whole-copy ticket, dispatch, frame, code, pc, hot, code size |
| 17, byte-range cursor | run, whole-copy ticket, clock, source namespace, source owner, source byte address, target owner, target byte address, remaining bytes, valid bytes, direction |
| 18, pending byte-range cursor | run, subjob ticket, whole-copy ticket, source namespace, source owner, next source byte address, target owner, next target byte address, remaining bytes, valid bytes, direction |
| 19, partial-word request | run, subjob ticket, clock, source namespace, source owner, source word index, source byte offset, target owner, target word index, target byte offset, byte count, valid byte count |
| 20, zero-fill cursor | run, subjob ticket, clock, target owner, target word index, remaining full words |

The packed fields of channel 3 are namespace[0:3], source offset[3:8],
target word index[8:29], remaining full words[29:50], and direction[50:51].
The high thirteen bits are zero. Other address, owner, ticket and clock
coordinates retain their full widths.

Channel 7 carries the same semantic gas, height and paid extent as the
preceding unpacked interface, through the single canonical hot word. It
does not maintain an alternative unpacked ABI. Resume restores channel 2
using the completion clock.

## Dispatcher and lifetime of a job

Five dispatchers choose forward bulk, backward bulk, forward fragment,
backward fragment or full-word zero fill. Forward jobs advance the source
only by valid bytes; zero padding cannot wrap the source address. Backward
jobs require every remaining byte to be valid and process the highest
unfinished target bytes first. The opcode client chooses backward copying
for overlapping RAM ranges when the destination lies above the source.

A subjob ticket is its starting clock. The dispatcher retains the
whole-copy ticket separately in channel 18. Joining a completed nonempty
subjob checks that its completion clock is strictly greater than that
starting clock, then recreates channel 17. Both the dispatcher constructor
and pending-cursor consumer also require the subjob ticket to be strictly
greater than the whole-copy ticket; a zero-work continuation cannot justify
its own completion through an equal-ticket cycle. A zero remaining-byte cursor
emits whole-copy completion. Only that completion can consume the saved
channel-7 control record and resume EVM execution. An intermediate fragment
or word batch cannot resume it.

The engine catalogue therefore has 14 full-word bodies, 46 partial bodies,
five dispatchers, and six full-done/join/slice-done/zero/resume bodies: 71
source bodies. They reuse the fixed arithmetic chiplet registry. Resource
declaration and long-lived RAM/ROM allocation remain separate protocols;
no per-read or per-write component is introduced here.

## Concrete frame and image sizes

These are actual compiled sizes for representative source bodies. A primary
word is one committed K word, including unnamed compiler auxiliaries.
Arithmetic images count the raw word ports of arithmetic-chiplet calls.
Linked images additionally include two K words for each compressed resource
or callable-receipt tuple. Counts are live sizes before batch/PCS padding;
they do not predict proving time by themselves. The companion layout CSV
lists every body and its per-family invocation counts.

| Representative case | Primary words | Arithmetic image words | Linked live image words |
| --- | ---: | ---: | ---: |
| MLOAD aligned, within paid extent | 39 | 93 | 109 |
| MLOAD window 1, within paid extent | 57 | 135 | 155 |
| MSTORE aligned, within paid extent | 45 | 98 | 118 |
| MSTORE window 1, within paid extent | 66 | 148 | 172 |
| MSTORE8 window 1, within paid extent | 50 | 112 | 132 |
| Full aligned copy, separate target | 38 | 84 | 96 |
| Full aligned copy, first alias | 28 | 73 | 81 |
| Full copy window 1, separate target | 60 | 144 | 160 |
| Full copy window 1, first alias | 46 | 118 | 130 |
| Zero fragment, target window 1 | 39 | 95 | 103 |
| Partial source/target window 1, separate | 103 | 284 | 300 |
| Partial source/target window 1, first alias | 89 | 258 | 270 |
| Partial source/target window 1, second alias | 88 | 258 | 270 |

The partial boundary bodies are materially larger than full-word bodies.
This is an explicit initial implementation cost; the bulk loop uses the
full-word engine and does not repeat the partial mask construction for every
word. No visit-distribution or prover-time improvement is claimed here.

## Validation boundary

Leaf Lean compilation and the canonical exporter checked all 113 bodies.
Independent byte-array references checked 288 memory-opcode cases and 85
copy-body cases, with every body exercised. One complete linked proof covers
their arithmetic, histories and memory-helper call receipts. Changing a
growth result can remain locally valid in the opcode body, but the complete
proof rejects it because the charging helper authenticates that result.

Six additional copy jobs execute 63 genuinely connected body visits:
forward copying, higher-destination backward overlap, same-word overlap,
lower-destination forward overlap, a partial source followed by zero padding,
and all-zero padding with a maximal source address. Their initial and final
byte arrays agree with an independent memmove/zero-padding reference. Every
internal request, pending cursor and subjob completion cancels; only initial
requests, saved control, history endpoints and final execution control remain
at the public boundary. A complete proof accepts these connected jobs and
rejects a locally valid forged whole-copy ticket.

These checks establish the stated executable lowering boundary. They are
not formal Lean correctness theorems or a full-transaction/world-state
equivalence result. The 42 memory-opcode bodies are successful execution
paths; pessimistic/fault handling remains a separate family.

## Bounded-prefix packing change

Copy interval endpoints are explicitly checked in 0..32. The specialized
`BytePrefix.boundedFragment` projects the three whole-limb bits and uses
one Boolean product instead of four full-word comparison differences.
A six-bit range check plus q2·(count XOR 32q2) = 0 excludes counts 33..63;
there is no trusted width annotation. Its fragment result words shrink
from 14 to 10, and arithmetic images from 49 to 35. Ordinary valid-prefix
fragments contain two such masks and save eight primary words and 28
arithmetic image words. Tails and zero fragments save four and 14.
The unrestricted saturating prefix operation is unchanged.

The before and after exports/proofs are retained separately. All 66
bounded-prefix admission cases, the earlier opcode/engine references and
both complete linked regression proofs pass after the change. An explicit
equal-ticket, zero-remaining join is rejected. These are circuit-size and
lifetime checks; no proving-time improvement is claimed.
