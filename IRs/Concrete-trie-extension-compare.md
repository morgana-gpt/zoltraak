# Equal extension frontiers with branch-child lookahead

## Definition 1. Scope

A paired traversal work item describes an old trie cursor and a new trie
cursor under one prefix. Its selected-key count says how many execution
keys remain in that subtree. This module consumes a work item with count
zero when both cursors are extensions with the same remaining compact
path. It authenticates their equal child reference and opens that child
through the actual node parser, requiring a branch.

This is a finite resource-level PermCS construction. It is not an EVM
opcode, a trie update algorithm, root admission, or a proof of complete
root authentication. The implementation has four physical matrices and
no helper calls inside those matrices. Hashing, byte parsing, reference
decoding and immutable node declarations happen in the existing parser
components invoked by resource messages.

## Definition 2. Extension cursor

An extension cursor is the eight-word record

`[4, parentUID, remainingLength, 0, currentHP4]`.

`parentUID` identifies the original parsed extension and its readonly
child-reference history. `currentHP4` is its remaining path, represented
as an EVM 256-bit word with the first nibble at the most significant position.
The ordinary traversal maintains zero padding after `remainingLength`.
The original parent may have a longer path: prior traversal steps can
shorten the cursor while retaining its original UID and child reference.

Length zero is permitted here for an exhausted extension. Its child
still has to be a branch; exhaustion does not remove that obligation.
The component checks depth + remainingLength < 64 using an eight-bit sum.
It does not introduce another variable-width path-padding check.

## Definition 3. Work item

The input is the existing 37-word message

`[81, context[20], oldCursor[8], newCursor[8]]`.

The context is

`[run, role, owner[3], generation, depth, prefix[4], 0, zero4, zero4]`.

Thus the selected-key count and both selected-key suffixes are zero.
The prefix is right-aligned. The role is 0 for committed storage, 1 for
accounts, or 2 for discarded storage. The consumer binds that role and
does not change or authorize it. In particular this module does not
authorize account deletion or production of role 2 work.

The two cursors have identical `remainingLength` and `currentHP4`. A
shared body binds one UID in both cursors. A distinct body binds two
different UIDs and explicitly rejects aliasing. No outgoing work is
needed because this zero-key frontier has no selected descendant.

## Definition 4. Readonly child-reference history

For each original parent UID, the component reads its field-zero record:

`[78, parentUID, 0, timestamp, referenceKind, inlineSize, payloadEVM4]`.

It receives timestamp 0 and sends timestamp 1, preserving every other
field. The actual parent parser supplies the initial record and its
promised final endpoint. The shared body visits one record; the distinct
body visits two. Both records bind the same child fields. There is no
separate memory wrapper or reference service.

A hash body binds `referenceKind = 1`, `inlineSize = 0`, and
`payloadEVM4 = childClaim4`. The claim is an EVM digest, low limb first.
It checks childSize ≥ 32 unconditionally: an extension's child is never
a root reference, even if its parent was opened with root permission.

An inline body binds `referenceKind = 2` and `inlineSize = childSize`.
The summary claim contains the raw inline bytes in little-endian
64-bit carriers. Fixed limb reversal and byte swaps convert that claim
to the EVM payload convention of the reference history. The actual
inline parser enforces its size bound and canonical node encoding.

## Definition 5. Actual child opening

The hash body emits `[12, run, childTicket, payloadEVM4]`.
The inline body emits
`[75, run, childTicket, childSize, payloadEVM4]`.

Both consume the original parser summary, with all 19 fields bound:

`[76, run, childTicket, childView, childSize, childClock, sourceKind,`
`1, 0, zero4, 0, 0, childClaim4]`.

`sourceKind` is literal 0 for a hashed immutable buffer and 1 for inline
bytes. Node kind 1 is a branch. Its path length, path, value offset and
value length must all be zero. This component does not emit or fabricate
76, nor replace it with a cached replay. A leaf or another extension
cannot satisfy this summary, even when its reference equals both
parent references.

The existing branch parser authenticates all 16 child references,
requires at least two live children, and checks the actual empty 17th
field. Its unused branch-cache closing timestamps are zero, so all
16 histories cancel without readers. Buffer declarations and global
allocator ownership must close through their actual existing protocols.
No extra view, buffer, timestamp or allocator is created by this component.

The node parser's native Keccak receipt authenticates hashed bytes.
This local construction does not establish collision resistance or a
global collision-or-correct-root theorem.

## Definition 6. Physical input ABI

All physical inputs are 64-bit witness words. Shared bodies have 25;
distinct bodies have 26. The first eleven words are identical:

| Index | Meaning |
|---|---|
| 0 | run |
| 1 | role |
| 2–4 | three-limb owner; word 4 uses its low 32 bits |
| 5 | generation |
| 6 | depth |
| 7–10 | right-aligned four-limb prefix |

The shared suffix is:

| Index | Meaning |
|---|---|
| 11 | original parent UID |
| 12 | remaining extension length |
| 13–16 | current left-aligned HP path |
| 17 | child parser ticket |
| 18 | child view UID |
| 19 | child encoded byte size |
| 20 | child parser completion clock |
| 21–24 | child summary four-limb claim |

The distinct suffix inserts the second parent UID at index 12; all
subsequent fields shift by one. Old and new UIDs are indices 11 and 12.

Role, owner top limb, depth, remaining length and encoded size are
canonical computed port words with widths 2, 32, 7, 7 and 10. Role 3
is rejected. Discarded private high bits do not change public fields;
noncanonical public metadata fails actual message matching. UIDs,
tickets, clocks, generation, prefix and path limbs are preserved words.
The parent traversal supplies unique ticket and UID ownership and the
existing prefix/path invariants.

## Definition 7. Local obligations and refinement statement

Assuming the incoming work and parent reference histories are owned by
the caller, a valid execution consumes two equal remaining extension
paths and the same child reference, with a real branch opening of that
reference. It closes that zero-key equality frontier and returns the
readonly histories unchanged at timestamp 1. This statement remains an
unproved intended refinement; no theorem or Boolean proof is added.

Unequal public HP paths, changed reference fields, changed parser
metadata, or a nonbranch summary fail the complete permutation boundary.
They need not fail the small local Boolean matrix. Local guards cover
role, the strict eight-bit depth bound, hash-child minimum size, and
distinct-UID inequality. These two rejection mechanisms are separate.

## Definition 8. Factories and efficiency

`trieExtensionCompareWorkers` produces:

| Physical matrix | Inputs | Witness words | Boolean rows | Terms | Sends | Receives |
|---|---:|---:|---:|---:|---:|---:|
| trie_extension_compare_shared_hash | 25 | 26 | 28 | 119 | 2 | 3 |
| trie_extension_compare_distinct_hash | 26 | 28 | 92 | 437 | 3 | 4 |
| trie_extension_compare_shared_inline | 25 | 26 | 23 | 93 | 2 | 3 |
| trie_extension_compare_distinct_inline | 26 | 28 | 87 | 411 | 3 | 4 |

The total is 230 Boolean rows and 1,060 terms. The largest resource
tuple is trie work (channel flag 81) at 37 words; the library's existing 52-word maximum
does not grow. Byte swaps are fixed wiring. There is no barrel shifter,
256-bit path equality circuit, duplicate materialization, standalone
cache access component, or cryptographic circuit in these four bodies.
The distinct-UID guard accounts for the additional 64 rows.

Backend cost is additional and explicit: one child parser opening per
comparison, one/two original parent parses and openers in the linked
demonstrations, their actual native hash calls for buffer sources, and
the child branch's 16 reference decoder calls. Equality does not make
those parser/backend visits free.

## Definition 9. Executable validation and artifacts

The Lean module builds. Temporary executable checks compile the actual
matrices and recipes, including native Keccak, and compare the complete
resource boundary after padding all tuples to the common width.

Thirteen full parent-parser → shared/side-opener → comparison → actual
child-branch-parser pipelines pass with zero residuals. They cover all
four bodies under roles 0, 1 and 2, buffer and inline parents, and a
child branch at depth 63. The aggregate is 720 actual component visits,
including 13 branch parses, 227 reference decoder calls, 19 compact-path
decoder calls, 15 node-hash requests and 33 native Keccak permutations.
All raw-node declarations, allocator transitions and cache endpoints
close. The child branch cache has no readers and closes at timestamp 0.

Twelve malformed full-pipeline cases reject: unequal parent references,
a real nonbranch child, altered child metadata or hash claim, aliased
distinct UIDs, invalid depth, role 3, changed public remaining length,
changed public HP path, changed public role or UID, and a short hashed
child even under root-parent permission. Rejections distinguish local
matrix guards from mismatched actual 78, 76, 81 or parser-request ports.

Four additional interface cases accept exhausted extensions at depth 63
and independently match every input/output resource tuple. These are
isolated admitted-cursor boundaries, rather than a claim to have derived
an exhausted zero-key cursor through the whole traversal. Twelve local
checks reject depth/length pairs (64,0), (64,64) and (127,127) in all four
bodies; the eight-bit sum cannot wrap at 128.

Temporary artifacts, outside the source tree:

- `/tmp/evm-trie-extension-compare-workers.json`: four new definitions.
- `/tmp/evm-trie-extension-compare-linked.json`: focused parser/backend program.
- `/tmp/evm-trie-extension-compare-costs.csv`: actual compiler costs.
- `/tmp/evm-trie-extension-compare-report.json`: 13 complete cases and 12 rejections.
- `/tmp/evm-trie-extension-compare-interface-report.json`: exhausted/depth cases.
- `/tmp/evm-trie-extension-compare-frames.json`: complete positive execution frames.

There are no new source tests, example theorems or baseline proofs.
