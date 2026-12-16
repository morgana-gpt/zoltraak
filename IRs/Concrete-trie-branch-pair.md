# Distinct branch traversal

This page specifies the implemented branch stage for paired work whose old
and new cursors identify **different authenticated branch views**. A
[work message](Concrete-trie-work.md#definition-3-work-message) carries the
context and both cursors. An
[opened branch cursor](Concrete-trie-work.md#definition-2-cursor) is
`[3, viewId, 0, 0, zero4]`. Shared views use the separate
[shared branch stage](Concrete-trie-work.md#definition-5-shared-branch-cursor).
The stage emits selected child work; it does not discharge terminal
account/storage authentication.

## Definition 1. Paired branch cursor

A **paired branch cursor** is the 25-word tuple
`[83, workContext[20], oldViewId, newViewId, digit, remainingCount]`.
The [work context](Concrete-trie-work.md#definition-1-work-context) identifies
the execution, role, resource boundary, prefix and selected-key interval.
`digit` is the next field to check. `remainingCount` is the unassigned
selected-key count. Old and new view IDs are distinct and globally fresh.

`trie_branch_pair_begin` consumes the corresponding work message, checks
depth < 64 and different view IDs, canonicalizes the count to 32 bits,
and starts at digit 0 with remainingCount=keyCount. Zero keyCount is allowed:
then every frontier reference must be unchanged. Its physical inputs are
the work context and two view IDs, 22 words total.

## Definition 2. Unselected digit

`trie_branch_pair_skip` consumes the cursor at digit j < 16 and advances
it to j+1 without changing the context or remaining count. It directly
reads the entire
[reference history](Concrete-trie-nodes.md#definition-5-reference-history)
at `(oldViewId,j)` and `(newViewId,j)`, advancing each timestamp from 0 to 1.
Both reads use the **same** reference kind, inline size and payload words.
Therefore an unselected child can be skipped only if its old and new
references match exactly. The values are preserved in both histories.

Its inputs are 20-word context, old/new view IDs, digit, remaining count, and one
shared reference kind/size/four-limb payload, 30 words total. It has no independent
host equality predicate, hash call or resource-read component. A false
shared-reference hint fails the actual history permutation equation.

Canonical tries encode a given unchanged child in the same reference form.
Using exact reference equality here is sufficient for whole branch heads;
virtual path comparisons are a separate remaining work case.

## Definition 3. Selected digit

Each `trie_branch_pair_child_*` component consumes the cursor at j < 16 and
assigns a positive count m to that child. It reads both actual reference
histories at j, at 0→1, and emits a child work message with:

* depth increased by 1 and prefix `(prefix << 4) OR j`;
* count m and the supplied child first/last suffixes;
* old and new opaque cursors constructed from the corresponding old and
  new references, with opening requirement 0.

The four conformations `only`, `first`, `middle`, `last` obey the same
[count and interval rules](Concrete-trie-work.md#definition-5-shared-branch-cursor)
as shared branch children. The first/last parent suffix is reconstructed
as `(childSuffix >> 4) OR (j << 252)` in the corresponding incoming and
outgoing cursor ports. The actual messages enforce the equalities.
There is no 256-bit dynamic shift or gated equality on these boundaries.

Physical inputs are 20-word context, old/new view IDs, digit, remaining count,
child count, child first/last four-limb suffix each, and two reference records of
kind/size/four-limb payload, 45 words total. Arithmetic widths are 7 for depth,
5 for the digit cursor and 32 for counts. Reference values are linked by
the six-word whole-value history fields, without recomputing their codec.

## Definition 4. Completion and progress

`trie_branch_pair_finish` consumes the cursor at digit 16 and remaining
count 0. Its 22 inputs are the context and both view IDs. The finishing
digit and zero remaining count are literal port words; the component has
no Boolean equations.

Each digit stage increments a five-bit digit constrained below 16.
Thus exactly sixteen digit stages occur. Positive selected counts subtract
without underflow, and completion enforces their sum equal to keyCount.
The child depth increases by one. Distinct view IDs make the two history
reads separate even when their reference values happen to coincide.

## Definition 5. Runnable boundary

The Rust coordinator `trie_branch_pair::execute_open` opens the old and
new nodes through two actual node-parser executions and the
[single-side opening protocol](Concrete-trie-side-open.md). The new parser
starts from the old parser's advanced global allocator. Tickets may coincide;
the full hash/literal claims stay bound. Both parsers promise final reference
timestamps 1, because all sixteen fields are consumed once per view.

The incoming boundary is opaque parent work, the original allocator and both
sets of immutable source words. The outgoing boundary is child work, the
final allocator, both source declaration demands and both current source
word sets. Parser requests/summaries, intermediate work, paired branch
cursors and all reference records cancel internally.

The host supplies the old reference as the skip hint, without comparing
the actual new reference first. A changed unselected new field therefore
fails the compiled permutation boundary. Supplied child work is independently
compared to the actual emitted tuples. Source buffers and child work remain
open obligations; this is not a full trie-root acceptance statement.

## Definition 6. Compiled costs

| Component | IDs | Boolean rows per visit | Boolean terms |
|---|---:|---:|---:|
|Begin|1|65|319|
|Skip one unchanged digit|1|4|10|
|Only selected digit|1|137|496|
|First selected digit|1|138|657|
|Middle selected digit|1|139|818|
|Last selected digit|1|138|657|
|Finish|1|0|0|

The seven bodies total 621 Boolean rows and 2,957 terms. The longest
work tuple has 37 words; the loop cursor has 25. After opening/parsing,
the branch stage uses eighteen visits: begin, sixteen digit stages, finish.
Each unchanged digit costs four Boolean rows and two direct cache reads;
only selected digits emit recursive work. The parser checks each encoded
field once independently of these later traversal reads.

Actual complete executions covered 51 accepted pipelines: depths
0/1/31/63, zero through sixteen selected digits, hash/hash, inline/inline
and mixed source pairs, all three roles and the maximal 32-bit count.
Both parser allocations, both side openings, all sixteen digit stages and
the complete padded boundary were executed. Thirteen malformed jobs were
rejected, including changed unselected references, omitted updates,
count/suffix mismatches, wrong new digest and short non-root hash openings.
Changed unselected references were supplied by genuine new-node parser
executions; their local matrices remained valid and the history permutation
failed. This set also includes API-level allocator/cache ownership
rejections, distinguished from matrix/permutation failures.
Parent/child work reports were changed independently to verify
boundary rejection. No new source tests are added.

## Definition 7. Remaining refinement

Under authenticated branch views, well-formed incoming work and matching
history endpoints, the intended refinement states that this stage assigns
every selected key to its child work and preserves every unselected
frontier reference. Completeness constructs one valid stage per digit from
such a partition. Whole-traversal soundness, mixed branch/path heads,
terminal resource binding and root integration remain separate obligations.
No baseline Boolean proofs are added at this implementation-review stage.
