# Equality of distinct leaf frontiers

This concrete stage closes a [zero-key work message](Concrete-trie-frontier.md#definition-1-zero-key-context)
whose old/new cursors are different authenticated leaf views. It is needed
when insertion/deletion changes path compression: an unchanged leaf can have
different original compact paths while its current virtual subtree is equal.
The existing [shared-view identity](Concrete-trie-frontier.md#definition-3-shared-opened-branch-or-leaf)
costs zero rows when both cursors already use the same view.

## Definition 1. Comparable leaf frontier

A **comparable leaf frontier** has no selected keys, identical current
remaining HP paths and lengths on its two leaf cursors, and equal typed leaf
values. Its [work role](Concrete-trie-work.md#definition-1-work-context) is
0/2 for storage or 1 for accounts. The [decoded value role](Concrete-trie-leaves.md)
is respectively 0 or 1. Work role 2 remains a discarded-account mode; this
comparison stage does not authorize its production.

`trie_frontier_leaf_pair` receives work81 with count 0 and both selected-key
suffixes zero. Each cursor is `[5,viewId,64-depth,0,currentPath4]`.
The two view IDs must differ. The current path is shared in the actual receive
tuple. Its length is computed from depth, rather than supplied as another
independent witness word. Depth lies in 0…64, and owner/role fields have their
canonical widths. There is no outgoing work message.

Equal current paths and equal decoded values give equal leaf submaps at that
prefix. The original metadata and original HP paths need not coincide.
This stage compares account/storage values, not the contents of an account's
storage trie or code preimage independently.

## Definition 2. Materialization and value equality

For each view, the component sends the actual
[cached request86](Concrete-trie-leaves.md#definition-1b-cached-request86),
with the complete original metadata and appropriate decoded value role.
It receives the corresponding Ready80 with the same fields and original
clock+1. Only genuine parsing supplies the
[immutable metadata85](Concrete-trie-leaves.md#definition-1a-deferred-leaf-view85)
that the existing decoder must match. The comparison never produces76.

The component receives each actual decoded79 record at timestamp0 and sends
it unchanged at1. **Both records use the same thirteen value words**:
nonce, balance-or-storage4, storageRoot4, codeHash4. Consequently value
equality follows from the matched histories, without 256-bit equality gates
for each field. The storage decoder supplies zero nonce/root/code fields
and a nonzero scalar. The account decoder supplies its canonical tuple.
Those codec conditions are not recomputed by this component.

Both fresh-view histories and original metadata must be genuine. Changed
values or coordinated false metadata guesses cannot be supplied by a
self-cancelling claim. The stage declares no current/original KV rows and
performs no raw secure-key hash: no raw keys are selected at this frontier.

## Definition 3. Physical input layout

There are 60 scalar input words:

| Inputs | Meaning |
|---|---|
|0…10| Zero-key context without its literal count/suffixes: run,role,owner3,generation,depth,prefix4 |
|11,12| Old and new leaf view IDs |
|13…16| Common current virtual HP path |
|17…31| Original old-view metadata, fifteen words |
|32…46| Original new-view metadata, fifteen words |
|47…59| Common decoded thirteen-word value |

Each fifteen-word metadata block is ticket,size,originalClock,sourceKind,
originalPathLength,originalPath4,valueOffset,valueLength,claim4. Its run and
view ID come from the common context/separate UID fields. The source claim
keeps the parser's original hash/literal byte convention.

The component has four sends and five receives. The largest is the37-word
work message; Ready/request packets have20 words and decoded records17.
There is no new channel flag, hash component or resource-read service.

## Definition 4. Costs and actual boundary executions

The body uses197 Boolean rows,720 terms and64 witness words. Its own
arithmetic is two64-bit constant clock increments, a distinct-UID guard and
small role/depth/length computations. Value comparison and current-path
identity use the actual permutation ports.

Materialization is additional work: two real storage decoders cost1,649 rows
each, or two account decoders6,386 each, plus their byte-backed components.
These costs are explicit rather than hidden in the197-row figure. Shared
UID equality instead uses the existing zero-row frontier and avoids decoding.
The distinct account case remains a candidate for a cheaper canonical-value
comparison implementation after complete call-tree review.

Nine complete parser/open/cached-decode/comparison pipelines pass, covering
storage, accounts, role2, depths0/32/64 and hashed/literal nodes. They begin
with opaque zero-key work, execute both actual side openings, close all raw
declarations and parser/metadata/decoded-value packets, and leave only the
advanced allocator. The fixture scope is this frontier protocol, not full
EVM or root authentication.

Nine malformed cases reject. Coordinated metadata changes in both decoder
and comparison leave only85 residuals; wrong shared values or different
actual decoded values leave only79 residuals. A wrong current path leaves
work81 residuals. Invalid role/depth and aliased UIDs reject locally.
No source tests, example theorems or baseline proof integration are added.
Temporary artifacts are `/tmp/evm-trie-leaf-compare-{workers.json,costs.csv,report.json,frames.json}`.

## Definition 5. Refinement target and remaining cases

Under genuine leaf views, typed metadata/value histories and the incoming
work invariants, an accepted complete comparison discharges exactly an
unchanged leaf submap with no selected keys. Completeness supplies the two
actual decoder traces for equal canonical values and sufficient source-clock
capacity. Original-view HP paths may differ after compression changes.
The local role2 consumer does not establish account deletion authorization.
The [extension-frontier comparison](Concrete-trie-extension-compare.md) and
[mixed branch/path splitter](Concrete-trie-mixed-branch.md) provide the
other local traversal cases. Account/storage terminals are implemented; complete
traversal/root resource binding and
the overall cryptographic refinement remain separate obligations.
