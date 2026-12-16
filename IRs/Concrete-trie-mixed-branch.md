# Mixed branch and compact-path splitting

These eight finite PermCS workers split [paired work](Concrete-trie-work.md#definition-3-work-message)
when at most one normalized cursor is a branch. They project authenticated
branch references and virtual compact paths at the same depth. Two branch
heads use the existing paired/shared branch stages. A uniform path head uses
the fixed-count jump stage. This stage leaves terminal authentication and
unselected-frontier equality to subsequent consumers of the emitted work.

## Definition 1. Context, cursors and physical inputs

The [work context](Concrete-trie-work.md#definition-1-work-context) has20 words:
run, role, owner3, generation, depth, prefix4, selected count, first suffix4,
last suffix4. A [cursor](Concrete-trie-work.md#definition-2-cursor) has8 words:
kind, view ID, length, requirement, payload4. Prefixes are right-aligned;
selected suffixes and compact paths are left-aligned EVM words.

Normalized cursors here have kind0 empty,3 branch,4 extension or5 leaf.
Empty cursors are entirely zero. Branches have a view ID and zero length,
requirement and payload. Compact paths retain their authenticated view ID,
positive length and path, with requirement0. Initial prefix/suffix padding
and authenticated cursor provenance are enclosing-work obligations.

Loop84 is `[84,context20,oldCursor8,newCursor8,digit,remainingCount]`,39 words.
Its parent cursors remain unchanged for the entire digit loop.

| Workers | Physical inputs |
|---|---|
| `trie_mixed_branch_begin` | Context0…19, old20…27, new28…35:36 words |
| `trie_mixed_branch_skip_empty` | Loop payload: context0…19, old20…27, new28…35, digit36, remaining37:38 words |
| `trie_mixed_branch_child_only`, `_first`, `_middle`, `_last` | Loop payload0…37, child count38, first suffix39…42, last suffix43…46, reference kind47, size48, payload49…52:53 words |
| `trie_mixed_branch_child_zero` | Loop payload0…37, reference kind38, size39, payload40…43:44 words |
| `trie_mixed_branch_finish` | Context and parent cursors0…35:36 words |

The six-word reference hint is shared between the two sides. Begin excludes
two branch heads, so only one side can use that hint as an actual cache read.

## Definition 2. Begin and ownership of the split

Begin consumes Work81 and emits Loop84 at digit0, remainingCount=N. It checks
role0…2, depth d<64, selected count N>0, kinds0/3/4/5, positive compact-path
lengths at most64−d, and absence of two branch heads. Public role, owner's
top32 bits, depth7, count32, kinds3 and lengths7 use computed canonical ports.
The empty handle and inactive path/length fields are masked to zero; the
requirement ports are literal0. Thus noncanonical incoming public fields
cannot match the begin receive, even when no local equation rejects them.

Let f and l be the first nibble of the selected first/last suffix, and hₛ
the first nibble of each active compact path. A split is admitted exactly
when a branch is present, f≠l, or hₛ≠f for some active compact path. Otherwise
the fixed-count jump stage owns the transition. Begin canonicalizes parent
types once; the rooted Loop84 chain preserves those same complete heads.

## Definition 3. Projection at one digit

For digit j∈{0,…,15}, each side projects independently:

- A branch reads its complete actual reference78 at field j, timestamp0→1.
  The result is the opaque cursor `[kind,0,inlineSize,0,payload4]`.
- A compact path whose first nibble equals j retains its kind/view ID,
  subtracts one from its length, and shifts the path left by4 bits.
- A compact-path miss or empty cursor projects to the canonical empty cursor.

Every hint-derived kind, size and payload contribution is masked by that
side's actual branch bit. Complete reference78 tuples remain present on an
inactive side as identical0→0 pairs, so they cancel without reading any cache.
Even arbitrary nonzero inactive hints cannot affect the projected cursor.
Actual parser-produced reference histories establish valid reference types,
hash size0 and canonical inline size/payload; private hints do not establish
these facts by themselves.

An extension of length1 projects to kind4, length0 and zero path. It is
not resolved inside the digit step. The existing
[exhausted-extension normalizers](Concrete-trie-side-open.md#definition-4-exhausted-extension-inputs)
subsequently read field0. Shared virtual extensions therefore require only
one later cache read, rather than two aliasing reads during projection.

## Definition 4. Positive selected intervals

A positive step emits one child Work81 with depth d+1, prefix `(prefix<<4)|j`,
selected count m>0 and projected cursors. Child first/last suffixes discard
the introduced low nibble by fixed wiring. The same canonical suffixes
reconstruct their parent boundaries as `(childSuffix>>4)|(j<<252)`.
No dynamic mask depending on depth is computed.

The four positions enforce the same interval accounting as paired branches:
`only` has r=N and m=r; `first` has r=N and m<r; `middle` has r<N and m<r;
`last` has r<N and m=r. The corresponding parent first/last boundaries are
matched through the reconstructed receive ports. Each step advances digit
to j+1 and remaining count to r−m. Counters use32 bits and digit uses5 bits;
no256-bit arithmetic is used for these counters. Full selected-key ordering,
provenance and suffix padding are completed by the enclosing traversal and
terminal hash/prefix/zero-suffix obligations.

## Definition 5. Unselected digits and finish

The cheap empty skip receives a branch reference with literal kind/size/
payload zero, or requires a compact-path miss. It emits no child work and
uses no payload muxes. A real nonempty reference cannot be skipped: its
actual reference78 history would remain unmatched.

The zero-child step is available only when BOTH projected cursors are
nonempty. It emits Work81 with count0 and two literal zero suffixes, preserves
r and advances the digit. That work is an explicit obligation for later
frontier equality. A one-sided nonempty unselected change cannot use either
this step or the empty skip. Zero children still increase depth to d+1.

Finish receives only digit16 and remainingCount0, fixed directly in its port.
It emits no control. Consequently a completed rooted loop visits all16 digits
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

Total:7,340 Boolean rows and23,710 terms. Generic child projection pays for
branch/compact-path payload masks. The common empty skip avoids that cost.
All new resource/control tuples fit39 words; the linked program's existing
Keccak receipt remains52 words. No baseline Boolean Keccak is introduced.

Temporary execution artifacts contain45 accepted complete pipelines and28
malformed cases. Accepted pipelines use real hashed/literal node parsing,
old/new/shared opening, all16 mixed digit steps, finish and actual raw-node
declarations. They cover both branch sides, depths0/31/63, all four positive
positions, zero-count frontier children, the maximum32-bit count, shared
virtual extensions, arbitrary inactive complete hints, and reused tickets
with different full hash claims. A shared length1 extension is projected
without a cache read and then normalized through the actual one-read shared
normalizer. Child prefix/count/suffix/cursor boundaries are independently
constructed; only those child work obligations and the allocator remain open.

Rejected cases include changed source claims, unauthorized short hashed roots,
wrong expected-branch requirements, noncanonical requirements/cursor fields,
depth64, exhausted/overlong paths at begin, two branch heads, uniform paths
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
