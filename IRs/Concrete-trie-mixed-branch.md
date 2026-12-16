# Mixed branch and compact-path splitting

These eight finite PermCS components split [paired work](Concrete-trie-work.md#definition-3-work-message)
when at most one normalized cursor is a branch. They project authenticated
branch references and virtual compact paths at the same depth. Two branch
heads use the existing paired/shared branch stages. A uniform path head uses
the fixed-count jump stage. This stage leaves terminal authentication and
unselected-frontier equality to subsequent consumers of the emitted work.

## Definition 1. Context, cursors and physical inputs

The [work context](Concrete-trie-work.md#definition-1-work-context) has 20 words:
run, role, three-limb owner, generation, depth, four-limb prefix, selected count, first four-limb suffix,
last four-limb suffix. A [cursor](Concrete-trie-work.md#definition-2-cursor) has 8 words:
kind, view ID, length, requirement, four-limb payload. Prefixes are right-aligned;
selected suffixes and compact paths are left-aligned EVM words.

Normalized cursors here have kind 0 empty,3 branch,4 extension or 5 leaf.
Empty cursors are entirely zero. Branches have a view ID and zero length,
requirement and payload. Compact paths retain their authenticated view ID,
positive length and path, with requirement 0. Initial prefix/suffix padding
and authenticated cursor provenance are enclosing-work obligations.

mixed-trie branch loop (channel flag 84) is `[84, context[20], oldCursor[8], newCursor[8], digit, remainingCount]`,39 words.
Its parent cursors remain unchanged for the entire digit loop.

| Components | Physical inputs |
|---|---|
| `trie_mixed_branch_begin` | Context 0…19, old 20…27, new 28…35:36 words |
| `trie_mixed_branch_skip_empty` | Loop payload: context 0…19, old 20…27, new 28…35, digit 36, remaining 37:38 words |
| `trie_mixed_branch_child_only`, `_first`, `_middle`, `_last` | Loop payload 0…37, child count 38, first suffix 39…42, last suffix 43…46, reference kind 47, size 48, payload 49…52:53 words |
| `trie_mixed_branch_child_zero` | Loop payload 0…37, reference kind 38, size 39, payload 40…43:44 words |
| `trie_mixed_branch_finish` | Context and parent cursors 0…35:36 words |

The six-word reference hint is shared between the two sides. Begin excludes
two branch heads, so only one side can use that hint as an actual cache read.

## Definition 2. Begin and ownership of the split

Begin consumes trie work (channel flag 81) and emits mixed-trie branch loop (channel flag 84) at digit 0, remainingCount=N. It checks
role 0…2, depth d<64, selected count N>0, kinds 0/3/4/5, positive compact-path
lengths at most 64−d, and absence of two branch heads. Public role, owner's
top 32 bits, depth 7, count 32, kinds 3 and lengths 7 use computed canonical ports.
The empty handle and inactive path/length fields are masked to zero; the
requirement ports are literal 0. Thus noncanonical incoming public fields
cannot match the begin receive, even when no local equation rejects them.

Let f and l be the first nibble of the selected first/last suffix, and hₛ
the first nibble of each active compact path. A split is admitted exactly
when a branch is present, f≠l, or hₛ≠f for some active compact path. Otherwise
the fixed-count jump stage owns the transition. Begin canonicalizes parent
types once; the rooted mixed-trie branch loop (channel flag 84) chain preserves those same complete heads.

## Definition 3. Projection at one digit

For digit j∈{0,…,15}, each side projects independently:

- A branch reads its complete actual parsed-reference history (channel flag 78) at field j, timestamp 0→1.
  The result is the opaque cursor `[kind, 0, inlineSize, 0, payload[4]]`.
- A compact path whose first nibble equals j retains its kind/view ID,
  subtracts one from its length, and shifts the path left by 4 bits.
- A compact-path miss or empty cursor projects to the canonical empty cursor.

Every hint-derived kind, size and payload contribution is masked by that
side's actual branch bit. Complete parsed-reference history (channel flag 78) tuples remain present on an
inactive side as identical 0→0 pairs, so they cancel without reading any cache.
Even arbitrary nonzero inactive hints cannot affect the projected cursor.
Actual parser-produced reference histories establish valid reference types,
hash size 0 and canonical inline size/payload; private hints do not establish
these facts by themselves.

An extension of length 1 projects to kind 4, length 0 and zero path. It is
not resolved inside the digit step. The existing
[exhausted-extension normalizers](Concrete-trie-side-open.md#definition-4-exhausted-extension-inputs)
subsequently read field 0. Shared virtual extensions therefore require only
one later cache read, rather than two aliasing reads during projection.

## Definition 4. Positive selected intervals

A positive step emits one child trie work (channel flag 81) with depth d+1, prefix `(prefix<<4)|j`,
selected count m>0 and projected cursors. Child first/last suffixes discard
the introduced low nibble by fixed wiring. The same canonical suffixes
reconstruct their parent boundaries as `(childSuffix>>4)|(j<<252)`.
No dynamic mask depending on depth is computed.

The four positions enforce the same interval accounting as paired branches:
`only` has r=N and m=r; `first` has r=N and m<r; `middle` has r<N and m<r;
`last` has r<N and m=r. The corresponding parent first/last boundaries are
matched through the reconstructed receive ports. Each step advances digit
to j+1 and remaining count to r−m. Counters use 32 bits and digit uses 5 bits;
no 256-bit arithmetic is used for these counters. Full selected-key ordering,
provenance and suffix padding are completed by the enclosing traversal and
terminal hash/prefix/zero-suffix obligations.

## Definition 5. Unselected digits and finish

The cheap empty skip receives a branch reference with literal kind/size/
payload zero, or requires a compact-path miss. It emits no child work and
uses no payload muxes. A real nonempty reference cannot be skipped: its
actual parsed-reference history (channel flag 78) history would remain unmatched.

The zero-child step is available only when BOTH projected cursors are
nonempty. It emits trie work (channel flag 81) with count 0 and two literal zero suffixes, preserves
r and advances the digit. That work is an explicit obligation for later
frontier equality. A one-sided nonempty unselected change cannot use either
this step or the empty skip. Zero children still increase depth to d+1.

Finish receives only digit 16 and remainingCount 0, fixed directly in its port.
It emits no control. Consequently a completed rooted loop visits all 16 digits
in order, conserves the positive selected count, and cannot silently drop an
unselected nonempty side. Begin's N>0 excludes recursively splitting zero-count
frontier work with this same stage. Exhausted-extension normalization removes
a zero-length extension at the same depth; the next opening demands a branch.
These are local progress facts, not a proved global traversal theorem.

## Definition 6. Costs and actual execution

`trieMixedBranchWorkers` exports exactly eight matrices, with no helper calls:

| Body | Rows | Terms | Witness words |
|---|---:|---:|---:|
| Begin |758|2,560|46|
| Empty skip |18|66|39|
| Positive only |1,336|4,177|65|
| Positive first |1,337|4,338|70|
| Positive middle |1,338|4,499|74|
| Positive last |1,337|4,338|70|
| Zero child |1,216|3,732|63|
| Finish |0|0|36|

Total:7,340 Boolean rows and 23,710 terms. Generic child projection pays for
branch/compact-path payload masks. The common empty skip avoids that cost.
All new resource/control tuples fit 39 words; the linked program's existing
Keccak receipt remains 52 words. No baseline Boolean Keccak is introduced.

Temporary execution artifacts contain 45 accepted complete pipelines and 28
malformed cases. Accepted pipelines use real hashed/literal node parsing,
old/new/shared opening, all 16 mixed digit steps, finish and actual raw-node
declarations. They cover both branch sides, depths 0/31/63, all four positive
positions, zero-count frontier children, the maximum 32-bit count, shared
virtual extensions, arbitrary inactive complete hints, and reused tickets
with different full hash claims. A shared length 1 extension is projected
without a cache read and then normalized through the actual one-read shared
normalizer. Child prefix/count/suffix/cursor boundaries are independently
constructed; only those child work obligations and the allocator remain open.

Rejected cases include changed source claims, unauthorized short hashed roots,
wrong expected-branch requirements, noncanonical requirements/cursor fields,
depth 64, exhausted/overlong paths at begin, two branch heads, uniform paths
that belong to jump, broken count/boundary conservation, changed child prefix,
wrong complete cache references, matching HP skips, and an unselected new
nonempty reference falsely presented as empty. Both local matrix equations
and full padded message multisets are checked. These executions do not prove
root authentication, selected-key provenance or completion of the emitted
zero-frontier/terminal work; those remain separate stages and refinements.

Artifacts: `/tmp/evm-trie-mixed-branch-workers.json`,
`/tmp/evm-trie-mixed-branch-costs.csv`,
`/tmp/evm-trie-mixed-branch-report.json`, and
`/tmp/evm-trie-mixed-branch-frames.json`. The harnesses remain temporary;
no source tests or semantic proofs were added.
