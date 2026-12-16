# Concrete fixed-count paired-trie jumps

These 64 resource components consume one paired
[work message](Concrete-trie-work.md#definition-3-work-message) and emit one
work message after a maximal common-path jump. They inline the
[fixed-count geometry](Concrete-trie-geometry.md); there is no second geometry
component layer. They do not open nodes, read caches, split selected rows or
authenticate terminal values. Their output remains an outstanding work
obligation, with strictly less remaining secure-path depth.

## Definition 1. Work and jumpable cursors

The incoming and outgoing messages both have 37 words:
(81, 20-word work context, eight-word old cursor, eight-word new cursor).
The twenty-word context is
(run,role,owner₀,owner₁,owner₂,generation,depth,four-limb prefix,keyCount,
four-limb first suffix,four-limb last suffix), using the
[work-context representation](Concrete-trie-work.md#definition-1-work-context).
Prefixes are right-aligned. First/last selected-key suffixes are left-aligned
after dropping depth nibbles. Owner₂ has 32 significant bits, role is 0…2,
and keyCount is a positive 32-bit selected-key count.

Each eight-word cursor is (kind,handle,length,requirement,four-limb payload). The jump
components admit only:

| Kind | Incoming cursor |
|---|---|
| 0 | Empty: handle, length, requirement and payload are all zero |
| 4 | Opened/virtual extension: active remaining HP path, positive length, requirement zero |
| 5 | Opened/virtual leaf: active remaining HP path, positive length, requirement zero |

An active length is at most 64−depth. Its handle identifies the authenticated
view, and its payload is the remaining left-aligned HP path. View provenance,
HP zero padding and kind-specific topology are inherited from opening and
previous work stages. In particular, opening establishes the leaf's full
remaining-key length and the extension's shorter path. A jump preserves these
invariants; it does not authenticate an arbitrary supplied view handle.

Opaque reference kinds 1/2, branch kind 3 and exhausted HP inputs with length
zero are not jumpable. Other resource stages own their opening, splitting,
normalization or terminal handling. The
[cursor definitions](Concrete-trie-work.md#definition-2-cursor) give their
separate meanings.

## Definition 2. Fixed count and maximality

`trie_jump_c`, for c = 1…64, fixes c at component construction time. Count is
not an additional witness word or control-message field. The named
[geometry builder](Concrete-trie-geometry.md#definition-3-fixed-count-and-jump-validity)
enforces depth+c ≤ 64, sufficient active path lengths and maximality.
Consumed-segment equality is bound by the actual receive tuple as described
in [Definition 3](#definition-3-common-head-binding-through-the-receive-tuple).

The first c nibbles of both selected-key suffixes and every active HP path
must agree. If there is remaining secure depth and every active path extends
past c, their next nibbles must not all agree. A jump may therefore stop when
an active path is exhausted, when streams diverge next, or at depth 64.
There is no count-zero body. When no first nibble is common, another work
case must handle that boundary.

The depth sum is computed in eight bits before checking its bound. A sum of
128 cannot wrap to zero. All path/key shifts are fixed by c and use nine-bit
constants, preserving the full 256-bit shift at c = 64. No dynamic barrel
shift, CLZ or variable-width prefix-canonicality check is introduced.
The caller retains prefix < 16^depth and the selected interval's first/last
key provenance, as specified by the
[geometry contract](Concrete-trie-geometry.md#definition-1-word-and-prefix-representation).

## Definition 3. Common-head binding through the receive tuple

For the fixed count c, form a static mask selecting the high 4c bits.
firstSuffix supplies that common head directly. The received lastSuffix is
(firstSuffix AND headMask) OR (privateLastSuffix AND NOT headMask), retaining
its private tail. The received context binds this reconstructed entire word.
Likewise, each private HP path supplies only its remaining tail, with its
consumed head reconstructed from firstSuffix. All reconstructed unmasked
words are passed to the geometry builder, so the local common-head comparisons
simplify structurally to identical wiring.

Each reconstructed HP path is masked once by its cursor's activity bit. An
actual incoming work message whose selected last-suffix head or active path
head differs cannot match this receive. Their identities are enforced by the
permutation equation, without separate wide equality checks. Altering
discarded private heads changes no received public head. The next nibble and
remaining tail bits still come from the matched streams, so the geometry's
maximality check remains necessary.

The same masked path supplies the outgoing path through a fixed left shift.
This shares one 256-bit activity mask per side between receive and send.
There is no second 256-bit output mux. The result equals the geometry's
remaining-path formula for the path actually received. Empty cursors receive
and send a literal-zero path regardless of discarded private tail bits.

## Definition 4. Canonical metadata binding

All narrow metadata is bound through computed canonical receive/send words:
role uses two bits and is checked ≤ 2; owner₂ uses 32 bits; depth and HP lengths
use seven; keyCount uses 32; cursor kind uses three and is restricted to
0, 4 or 5. Activity is exactly kind's high bit under that kind restriction;
it is not a free activity witness. Positive keyCount and the geometry's
positive active-path length bounds are actual matrix constraints.

The cursor requirement fields are literal zero in both ports. Each empty
cursor's handle and input length are activity-masked to zero, as is its path
in [Definition 3](#definition-3-common-head-binding-through-the-receive-tuple).
Active handles and kinds are preserved exactly.

Discarded upper private carrier bits are not pinned individually. They cannot
alter public metadata: a public word with those upper bits set cannot match
the computed canonical receive word. Likewise a nonzero public requirement,
empty handle, empty length or empty payload cannot match. This differs from
requiring every irrelevant private input bit to be zero; the actual work
message is the boundary being validated.

## Definition 5. Outgoing work and progress

The new depth is depth+c. The right-aligned prefix appends the common c
nibbles, and both left-aligned selected-key suffixes shift left by 4c.
Each active cursor keeps its kind and handle, reduces length by c and shifts
its path left by 4c. Empty cursors remain exactly canonical empty cursors.
Run, role, owner, generation and keyCount are preserved.

An extension exhausted by this jump remains kind 4 with the same view handle,
length zero and zero path, under the incoming HP-padding invariant. Its
separate extension resolver must follow the authenticated child reference;
the jump does not change it to an opaque cursor itself. A leaf exhausted at
secure depth 64 similarly remains kind 5 with length/path zero for terminal
value handling. Neither exhausted cursor can be consumed again by a positive
jump. No view handle or authenticated node fact is silently discarded.

Each body has exactly one trie work (channel flag 81) receive and one trie work (channel flag 81) send. Since c > 0,
remaining secure depth decreases strictly. There are no helper calls, cache
accesses, allocations, timestamps or other emitted obligations in this stage.

## Definition 6. Physical input interface and factory

The 36 physical inputs are exactly the work-message payload, omitting channel flag 81:

| Indices | Inputs |
|---|---|
| 0…5 | run, role, three-limb owner, generation |
| 6 | depth |
| 7…10 | four-limb prefix |
| 11 | keyCount |
| 12…15 | four-limb first suffix |
| 16…19 | four-limb last suffix |
| 20…27 | old kind, handle, length, reserved requirement, four-limb payload |
| 28…35 | new kind, handle, length, reserved requirement, four-limb payload |

Requirement inputs 23 and 31 are reserved; the ports bind literal zero.
There are no additional expected results, activity flags or helper hints.
The last selected suffix and each active payload discard private consumed-head
bits as described
in [Definition 3](#definition-3-common-head-binding-through-the-receive-tuple).
The remaining private data is bound through the actual work receive.

`trieJumpWorkers` returns exactly `trie_jump_1` through `trie_jump_64`.
Construction rejects counts outside 1…64. The local builder is `trieJump`.
The maximum tuple has 37 words. The geometry is inlined and contributes no
additional registered component IDs or call receipts.

## Definition 7. Refinement and composition obligations

The intended later refinement states that an accepted complete transition
consumes exactly one jumpable incoming work message satisfying the
[maximal-jump predicate](#definition-2-fixed-count-and-maximality) and emits
exactly its continuation from
[Definition 5](#definition-5-outgoing-work-and-progress). Input identity includes
the path heads enforced by permutation matching. Canonical empty fields and
metadata are properties of the actual work messages, regardless of irrelevant
private carrier bits.

The finite matrices and actual permutation ports are implemented. Their
refinement proofs remain deferred. Complete trie authentication still requires
owned trie work (channel flag 81) production/consumption, authenticated views, canonical HP padding,
secure-key/selected-interval provenance, count partitions, terminal history
binding and root admission/finalization. These components do not close those
outstanding obligations on their own.

## Measured costs and actual work-message executions

| Fixed count | Boolean rows | Boolean terms | Witness words |
|---|---:|---:|---:|
| 1 | 793 | 2,626 | 47 |
| 16 | 772 | 2,511 | 43 |
| 32 | 766 | 2,479 | 40 |
| 48 | 773 | 2,513 | 37 |
| 63 | 788 | 2,602 | 38 |
| 64 | 726 | 2,298 | 34 |

Across all 64 bodies, costs are 726…797 Boolean rows, 2,298…2,635 terms and
34…47 witness words per visit. The family totals 50,503 rows and 166,279 terms.
Every body has one send and one receive, no native rows and no helper calls.
Witness counts are the complete compiler allocation. No separate Boolean
high-bit pins or full-word head equality is hidden in another component.
Receive reconstruction of the selected last-suffix head removes 4c Boolean
equalities from each fixed body, saving 8,320 rows across the family.

Temporary actual-matrix/permutation executions cover every count 1…64,
leaf pairs, empty pairs, mixed extension/leaf sides, old/new extension
exhaustion and terminal leaf exhaustion. Additional cases check interior
depths, ordered selected-key suffix bounds, discarded private heads/upper
metadata bits and canonical empty fields. Independent Python integer/nibble
construction checks both 37-word boundary messages. All 394 accepted work
transitions close with zero residuals and exactly one component visit each.

The 574 rejected cases include branch/opaque/invalid kinds, exhausted HP input,
zero selected count, suffix mismatch, overlong paths, nonmaximal jumps, depth
overflow including 64+64, nonzero public requirements/empty fields and
noncanonical public metadata. Bad public path and selected-suffix heads fail permutation matching;
ignored private head bits are not claimed to fail local matrix checks.
Construction separately rejects counts 0 and 65.

Artifacts are `/tmp/evm-trie-jump-workers.json`,
`/tmp/evm-trie-jump-costs.csv`, `/tmp/evm-trie-jump-report.json` and
`/tmp/evm-trie-jump-frames.json`. The temporary runner is
`/tmp/check-trie-jump.py`. No source tests, example theorems or baseline proofs
are added.
