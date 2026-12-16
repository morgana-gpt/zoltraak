# Zero-key unchanged frontiers

These five concrete workers discharge the identity cases of a
[work message](Concrete-trie-work.md#definition-3-work-message) with no
selected keys. They preserve the old subtree by requiring the new cursor
to identify exactly that same subtree. They have finite port arrays and
zero Boolean rows; there is no whole-trie equality predicate.

Their maximum tuple is the existing 37-word work message. Actual compiled
matrix/port executions covered all five cases. Changing the incoming count
to a positive count, or adding a hash expected-branch requirement, leaves
unmatched work. These boundary cases do not establish complete root
authentication and introduce no new source tests.

## Definition 1. Zero-key context

A **zero-key context** has the same
[work context](Concrete-trie-work.md#definition-1-work-context) fields, with
keyCount=0 and both selected-key suffixes zero. Its eleven physical words
are run, role, owner3, generation, depth and prefix4. The nine remaining
work-context words are literal zero ports. A work message with positive
keyCount cannot match these workers.

Depth, prefix, role and owner domains remain the incoming work invariant,
established by root admission and preserved by the producing traversal
stages. The identity workers do not repeat those domain checks.

## Definition 2. Empty and equal opaque references

`trie_frontier_empty` consumes two canonical empty cursors. Its physical
input is only the eleven-word zero-key context.

`trie_frontier_hash` consumes two hash cursors with the same four digest
limbs. Their root-permission bits may differ, but both expected-branch
bits must be zero. Its inputs are context11, digest4 and two requirement
hints, 17 words total. Canonical computed requirement ports retain only
bit 1, so a public branch requirement cannot be silently dropped.

`trie_frontier_inline` consumes two inline cursors with identical canonical
size and payload. Both requirement words are literal zero. Its inputs are
context11, inline size and payload4, 16 words total. The size uses a five-bit
canonical port. Reference syntax and zero padding come from the reference
decoder; root admission supplies hash roots, rather than arbitrary inline
references.

An unchanged opaque reference reuses the old subtree without hashing or
parsing it again. Correctness is conditional on the old trie and incoming
cursor invariants of the complete authentication statement. These workers
do not certify an arbitrary witness-supplied reference's syntax by itself.

## Definition 3. Shared opened branch or leaf

`trie_frontier_branch` consumes two opened branch cursors with the same
authenticated view ID. Its inputs are context11 and that view ID, 12 words.
No reference-cache field needs to be read again.

`trie_frontier_leaf` consumes two leaf cursors with the same authenticated
view ID, remaining path length and remaining path payload. Its inputs are
context11, view ID, length and path4, 17 words. The length has a seven-bit
canonical receive port. Equal view and equal virtual path preserve the
same original leaf value without materializing its account/storage decoder.

The matched ports require the two cursors to have the same complete fields.
An unrelated view ID or different path cannot match through private hints.

## Definition 4. Scope and remaining cases

There is no direct extension frontier closer. An extension's canonical
branch-child obligation must still be established, including any required
lookahead outside selected paths. Exhausted extensions normalize through
their actual reference history and an expected-branch opaque cursor.

Two different opened leaf views may nevertheless represent equal virtual
subtrees after path compression changes. Their typed decoded values must
be compared by a separate leaf case. Mixed branch/path and nonempty extension
frontiers also remain separate traversal work. The five identity workers
do not claim those cases or complete state-root authentication.
