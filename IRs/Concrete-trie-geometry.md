# Fixed-count paired-traversal jump geometry

This module builds finite bit-vector expressions for one sparse paired-trie
path jump. The parent traversal inlines them in its resource jump body. This
module registers no component family, emits no resource messages and performs
no hashing, opening, cache read, row partition or old/new value authentication.
It supplies the bounded geometry and maximality condition for that transition.

## Definition 1. Word and prefix representation

A word is an unsigned integer modulo W = 2²⁵⁶, stored in four EVM scalar
carriers, low limb first. A traversal depth d is a seven-bit integer, with
0 ≤ d ≤ 64. The traversal prefix p is RIGHT-aligned: its d nibbles occupy
the low 4d bits, with the earliest nibble most significant within that span.
The caller maintains p < 16ᵈ, starting from p = 0 at depth zero.

The builder does not check prefix canonicality through a variable-width mask.
Its word formulas are defined modulo W for every input p. Under the caller's
prefix invariant, their concatenation has no lost nonzero prefix bits.
This distinction avoids a dynamic prefix-alignment or canonicality circuit.

## Definition 2. Selected-key suffix and active path

A selected-key suffix is LEFT-aligned. If h is a selected 64-nibble secure
key and d nibbles have already been consumed, its suffix word is
(h ≪ 4d) mod W. The next nibble is at bits 252…255. At depth zero the suffix
is the full secure key; at depth 64 it is zero. `firstSuffix` and `lastSuffix`
are the suffixes of the first and last selected secure keys in the current
ordered interval. They are not full hashes once depth is positive.

An active compact path is a left-aligned path word with a seven-bit length.
The old and new activity arguments are one-bit expressions supplied by the
parent's cursor-kind checks. They decide which path participates in this
jump. Inactive path words and lengths may be arbitrary within their types;
their returned path and length are zero. The builder does not derive or change
activity flags. Reaching an active path's end does not silently deactivate it.

Upstream HP decoding supplies zero path padding, and suffix shifts maintain
zero padding after already-consumed key nibbles. The geometry predicate does
not add a variable-width padding check. Returned active path words use the
literal shift formula of [Definition 5](#definition-5-returned-geometry).
The caller must retain these representation invariants when it needs canonical
whole path words. Only meaningful nibbles participate in validity checks.

The selected interval and its first/last key provenance are caller obligations.
Comparing its two extremal suffixes is sufficient to identify the selected
keys' common prefix only when those interval obligations are established.

## Definition 3. Fixed count and jump validity

The jump count c is a construction-time natural number, 1 ≤ c ≤ 64. It is
not a witness scalar or a variable shift selector. Invalid construction counts
return an error. One parent resource body fixes one count.

Let head_c(x) denote the first c nibbles of a
[left-aligned stream](#definition-2-selected-key-suffix-and-active-path).
A valid jump requires:

- d ≤ 64 and d+c ≤ 64.
- For each active old/new path, c ≤ length ≤ 64−d.
- head_c(firstSuffix) = head_c(lastSuffix).
- For each active path x, head_c(x) = head_c(firstSuffix).
- The [maximality condition](#definition-4-maximality) below.

The depth addition uses an eight-bit sum before its comparison with 64 and
before returning a seven-bit depth. Thus an invalid sum such as 64+64 = 128
cannot wrap to an apparently valid zero. Remaining-depth subtraction is used
only under the simultaneous d ≤ 64 guard. Inactive paths do not impose length
or path-equality guards.

## Definition 4. Maximality

Take the streams firstSuffix, lastSuffix and every active old/new path.
If d+c < 64 and every active path has length greater than c, then the streams'
next nibbles, at position c, must not all agree. Otherwise the jump could
consume one more nibble and is rejected as nonmaximal.

If an active path has length exactly c, the jump may stop at that path boundary,
even if the other streams agree further. If depth reaches 64, it must stop.
When both paths are inactive, the universal length condition is vacuous, so
firstSuffix/lastSuffix alone determine whether the jump can extend.
For c = 64, no next-nibble expression is constructed at all; the depth bound
already forces d = 0 and a terminal jump.

## Definition 5. Returned geometry

For a valid [fixed jump](#definition-3-fixed-count-and-jump-validity), the named
returned expressions are:

| Field | Formula |
|---|---|
| `nextPrefix` | ((p ≪ 4c) OR (firstSuffix ≫ (256−4c))) mod W |
| `nextDepth` | d+c |
| `oldRemainingPath` | (oldPath ≪ 4c) mod W if oldActive, otherwise zero |
| `oldRemainingLength` | oldLength−c if oldActive, otherwise zero |
| `newRemainingPath` | (newPath ≪ 4c) mod W if newActive, otherwise zero |
| `newRemainingLength` | newLength−c if newActive, otherwise zero |
| `nextFirstSuffix` | (firstSuffix ≪ 4c) mod W |
| `nextLastSuffix` | (lastSuffix ≪ 4c) mod W |

All shifts and compared extracts are statically determined by c. Shift constants
use nine bits, preserving 256 for the c = 64 case. That case returns the whole
firstSuffix as nextPrefix and zeros both selected-key suffixes and path words.
No eight-bit constant is allowed to turn the full-word shift into a shift by
zero. Every accepted jump strictly increases depth; zero-count transitions
are outside this builder.

## Definition 6. Expression-builder interface

`trieJumpGeometry` takes these named arguments, in order:

| Argument | Type |
|---|---|
| `count` | Construction-time Nat, 1…64 |
| `«prefix»` | BVExpr 256; Lean escapes the reserved word `prefix` |
| `depth` | BVExpr 7 |
| `oldPath`, `oldLength`, `oldActive` | BVExpr 256, BVExpr 7, BVExpr 1 |
| `newPath`, `newLength`, `newActive` | BVExpr 256, BVExpr 7, BVExpr 1 |
| `firstSuffix`, `lastSuffix` | BVExpr 256 each |

It returns `Except String TrieJumpGeometry`. The structure contains the eight
fields of [Definition 5](#definition-5-returned-geometry) and
`zeroGuards : List (BVExpr 64)`. The parent must constrain every bit of every
zero guard. It supplies already-typed depth/length expressions and canonical
activity bits, normally through its own matched cursor representation.
The builder neither treats activity as a new permission primitive nor
introduces free cursor-kind choices.

The unconditional first/last segment comparison is emitted as static affine
word guards. Active-path comparisons reduce their mismatch to one bit before
activity gating. This avoids gating every compared bit separately. Remaining
path words and lengths are zeroed by their activity masks. The maximality
check compares only four-bit next nibbles and narrow length/depth expressions.
There is no general CLZ, variable-width prefix mask or barrel shifter.

No `NamedCircuit` or factory is registered in the source module. The parent
inlines this builder in exactly its own set of 64 resource jump bodies; there
is no extra pure geometry layer to dispatch or call.

## Definition 7. Refinement and composition obligations

The intended later refinement states that zero guards characterize the
[valid maximal jump](#definition-3-fixed-count-and-jump-validity) and that its
returned expressions equal the formulas of
[Definition 5](#definition-5-returned-geometry). Under the caller's
[prefix](#definition-1-word-and-prefix-representation), path, suffix and
[selected interval](#definition-2-selected-key-suffix-and-active-path)
invariants, these outputs represent the same traversal after consuming c
common nibbles. The bit-vector construction and finite witness recipes are
implemented; this proof connection remains deferred.

The caller must separately authenticate old/new cursors, active-path kinds,
selected bounds, underlying secure keys, view/cache provenance, row partitions
and its actual resource continuation. This builder supplies no standalone
trie-authentication or component-ownership theorem.

## Temporary pure ABI, measurements and execution evidence

Temporary kernels expose 25 arguments:
(four-limb prefix, depth, oldPath 4, oldLength, oldActive,
newPath 4, newLength, newActive, four-limb first suffix, four-limb last suffix).
They return 23 words:
(nextPrefix 4, nextDepth, oldRemainingPath 4, oldRemainingLength,
newRemainingPath 4, newRemainingLength, nextFirstSuffix 4, nextLastSuffix 4).
Their pure receipt has fifty words, including the two-word protocol header.
The zero guards are omitted from returned words and constrained internally.

The strict temporary ABI checks complete 64-bit carriers: three seven-bit
scalars and two one-bit scalars. Their 297 upper-bit pins add exactly 297 rows
and 297 terms. Cost-only lowerings omit these adapter pins to measure the
builder with already-typed expressions, as used by the parent resource body.
Those unpinned diagnostic kernels are not an alternate public interface.

| Fixed count | Typed-core rows | Typed-core terms | Strict ABI rows | Strict ABI terms |
|---|---:|---:|---:|---:|
| 1 | 617 | 2,076 | 914 | 2,373 |
| 16 | 664 | 2,345 | 961 | 2,642 |
| 32 | 724 | 2,703 | 1,021 | 3,000 |
| 48 | 793 | 3,115 | 1,090 | 3,412 |
| 63 | 860 | 3,540 | 1,157 | 3,837 |
| 64 | 814 | 3,296 | 1,111 | 3,593 |

Across all 64 counts, the typed core uses 617…864 Boolean rows and
2,076…3,540 terms. The strict temporary ABI uses 914…1,161 rows and
2,373…3,837 terms. Witness allocation is 34…35 words. There are no native
rows or helper calls. These are local geometry costs: parent cursor matching
and continuation constraints must still be measured in its resource bodies.

Actual temporary matrices cover every count 1…64 with both paths active,
one-sided path exhaustion and both paths inactive at the depth endpoint.
Additional cases check interior depths, disagreement in either active path's
next nibble, full-word shifts and intentional modulo behavior for arbitrary
prefix words. Independent Python integer/nibble construction checks every
returned limb. All 273 accepted calls satisfy the actual equations and their
fifty-word receipts close with zero residuals.

The 523 rejected cases cover suffix/path mismatches, short/overlong active
paths, nonmaximal counts, depth endpoints/overflow (including valid d = 64 plus c = 64) and
noncanonical temporary
scalar carriers. Construction rejects counts 0 and 65. The temporary source,
exports and execution remain outside the repository:
`/tmp/ExportTrieGeometry.lean`, `/tmp/evm-trie-geometry-kernels.json`,
`/tmp/evm-trie-geometry-core-cost-only.json`,
`/tmp/evm-trie-geometry-costs.csv`, `/tmp/evm-trie-geometry-core-costs.csv`,
`/tmp/evm-trie-geometry-report.json` and `/tmp/evm-trie-geometry-frames.json`.
No source test suite, example theorem or proof is added.
