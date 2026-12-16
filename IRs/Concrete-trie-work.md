# Concrete sparse paired trie work

This page specifies the message layouts and the implemented recursive
stages of the [paired trie plan](Concrete-trie.md#definition-3-paired-work).
The implementation opens shared or individual opaque references, splits
shared or distinct branch views, handles mixed branch/path splitting,
consumes maximal fixed-count path segments, and closes unchanged frontiers.
Storage terminals bind actual current/original KV histories; account terminals
bind account/lifecycle fields and code manifests. Child work
remains an explicit obligation until the enclosing traversal closes it.
The [storage coordinator](Concrete-trie-storage-traversal.md) closes complete
commit/discard work. Account witness routing and root admission/finalization
remain unfinished.
These stages do not yet authenticate a complete state transition.

## Definition 1. Work context

A **work context** identifies the requested keys below one secure prefix in
one paired account/storage subtree. Its twenty words are:

`[run, role, owner[3], generation, depth, prefix[4], keyCount, firstSuffix[4], lastSuffix[4]]`.

* `run` identifies the execution. `generation` identifies its resource
  boundary. Both have 64-bit carriers.
* `role` is 0 for committed persistent storage, 1 for accounts and 2 for
  persistent storage belonging to a final discarded account. Role 2 is
  introduced by an account terminal only after deriving final account absence;
  traversal stages preserve the role.
* `owner3` is the storage account address as three low-first limbs, with a
  32-bit top limb. The account role preserves this field as part of its
  context as well. No branch stage changes the owner.
* `depth` counts consumed secure-path nibbles and lies in 0…64.
  `prefix4` contains those nibbles **right-aligned**, in low-first EVM limbs.
  Root admission must establish prefix 0 at depth 0. Descendants append
  digits with fixed shifts, preserving prefix < 16^depth.
* `keyCount` is the number of selected raw keys, including selected absent
  keys, below this prefix. It fits 32 bits. It is not a count of present
  old or new trie values.
* `firstSuffix4` and `lastSuffix4` are the **left-aligned** secure-path
  suffixes of the first and last selected keys, after dropping `depth`
  nibbles. At depth 64 both are zero. Terminal key hashing and child-range
  links must establish their provenance; a branch does not hash the keys
  again.

The address and secure-path conventions are defined in
[Secure path and prefix](Concrete-trie.md#definition-1-secure-path-and-prefix).
The work context is preserved by direct permutation fields; it is not a
large local Boolean register update.

## Definition 2. Cursor

A **cursor** specifies one old or new subtree at the work context's prefix.
Its eight words are `[kind, handle, length, requirement, payload[4]]`.

| Kind | Meaning | Handle | Length | Payload |
|---|---|---|---|---|
|0|Empty subtree|0|0|Zero|
|1|Unopened hash reference|0|0|32-byte digest, EVM limbs|
|2|Unopened inline reference|0|1…31|Encoded bytes, left-aligned EVM limbs|
|3|Opened branch|Authenticated view ID|0|Zero|
|4|Opened or virtual extension|Authenticated view ID|Remaining HP nibbles|Left-aligned remaining HP path|
|5|Opened or virtual leaf|Authenticated view ID|Remaining HP nibbles|Left-aligned remaining HP path|

An unopened cursor's `requirement` has bit 0 set when its opening must be a
branch. A hash cursor additionally has bit 1 set when it is a root reference,
which permits an encoded node shorter than 32 bytes. Inline references have
no root bit. Opened/empty cursors have requirement 0. Reference forms and
node-view freshness are defined in
[Reference and virtual cursor](Concrete-trie.md#definition-2-reference-and-virtual-cursor).

The [parsed node summary](Concrete-trie-nodes.md#definition-2-parsed-node-summary)
supplies the original HP path and node kind. A virtual path can later shorten
that HP path while retaining the same view ID. Leaf values remain byte views
until [leaf decoding](Concrete-trie-leaves.md) is needed. The current branch
stages do not materialize leaf values.

## Definition 3. Work message

A **work message** is the 37-word tuple
`[81, workContext[20], oldCursor[8], newCursor[8]]`.
It requests a paired comparison/authentication below the context's prefix.
The [work cases](Concrete-trie.md#definition-4-work-cases-and-calls) describe
its intended complete meaning. Implemented stages consume one work message
and produce smaller work messages or local cursor messages.

An outgoing work message is an outstanding obligation, not an authenticated
terminal result. Complete root authentication must discharge every such
message, bind every selected key to its resource histories, and preserve
every unselected frontier.

## Definition 4. Shared opening

`trie_shared_open_hash` and `trie_shared_open_inline` consume a work message
whose old/new opaque references have identical kind, size and payload.
Their opening requirements may differ. They emit one actual parser request:

* Hash: `[12, run, ticket, digest[4]]`, the
  [node-hash request](Concrete-node-hash.md#definition-2-request-allocation-and-response).
* Inline: `[75, run, ticket, inlineSize, inlinePayloadEVM4]`, the
  [inline-opening request](Concrete-trie-nodes.md#definition-1-source-view).

The same component receives the corresponding original parsed summary 76 and
emits one work message with both cursors using that summary's fresh view ID.
The full claim and source kind are linked. A hash ticket does not need to be
unique. Literal claims in the summary use little-endian byte carriers; fixed
byte wiring converts them to the incoming cursor's EVM payload convention.

The component checks depth ≤64, branch depth <64, extension length less than
the remaining depth, and leaf length equal to the remaining depth. The
parser already establishes a nonempty extension path and canonical local
syntax. Either expected-branch requirement must hold. A hashed opening
must have size ≥32 unless **both** incoming cursors permit a root reference.
An empty parsed node produces two empty cursors; its view ID is not retained.

Physical inputs are the work context 20 followed by ticket, view ID, encoded
size, parser clock, parsed node kind, HP length, HP path 4, value offset,
value length, original claim 4, and old/new requirement words:38 words total.
The opening is one same-depth normalization stage and removes two opaque
heads. Its parser/hash loops have their own bounded progress.

## Definition 5. Shared branch cursor

A **shared branch cursor** is the 24-word tuple
`[82, workContext[20], viewId, nextDigit, remainingCount]`.
Both sides of the work message identify the same opened branch. Therefore
all unselected child references agree without scanning those fields again.

`trie_shared_branch_begin` consumes that work message, checks depth <64 and
keyCount >0, and starts the cursor at nextDigit 0 and remainingCount=keyCount.
Its 21 physical inputs are the work context and the shared view ID. It does
not duplicate the old/new cursor inputs.

Each child stage chooses digit j with nextDigit ≤j<16 and a positive child
count m. It advances nextDigit to j+1 and subtracts m from remainingCount.
Its four conformations describe the first/last selected digits:

| Conformation | Incoming remaining count r | Selected count m |
|---|---|---|
|only|r=keyCount|m=r|
|first|r=keyCount|0<m<r|
|middle|r<keyCount|0<m<r|
|last|r<keyCount|m=r|

The child stage receives the selected field's entire readonly
[reference record 78](Concrete-trie-nodes.md#definition-5-reference-history),
at timestamp 0, and sends the identical kind, size and payload at timestamp 1.
It emits one child work message with both cursors equal to that reference,
depth increased by 1 and prefix `(prefix <<4) OR j`. The child has count m
and supplied first/last suffixes. Its opening requirements are 0.

For the first selected child, the parent first suffix is exactly
`(childFirstSuffix >>4) OR (j <<252)`. The last selected child has the
corresponding equality for the parent last suffix. These equalities use the
actual cursor ports. They do not add a Boolean selector per path bit.
All prefix/suffix shifts are constant wiring; no 256-bit barrel shift is used.

Physical child inputs are work context 20, view ID, nextDigit lower bound,
remainingCount, chosen digit, child count, child first suffix 4, child last
suffix 4, reference kind, inline size and reference payload 4:39 words total.
The arithmetic widths are 7 for depth,5 for the digit cursor,4 for the chosen
digit and 32 for counts. Canonical computed words occupy the corresponding
ports; discarded private input bits cannot change a matched public field.

`trie_shared_branch_finish` consumes a cursor with remainingCount 0. It has
22 physical inputs, work context plus view ID and nextDigit, and no Boolean
rows. Positive child counts and strictly increasing digits bound the loop
by 16 child visits and establish conservation of the parent count.

## Definition 6. Runnable boundary and measured costs

The Rust coordinator `trie_shared::execute_open` and CLI command
`trie-shared-branch-open` execute the actual node parser, one shared opener,
branch begin, selected child stages and branch finish. The node parser
promises reference timestamp 1 exactly at selected fields, and 0 elsewhere.
All reference-cache endpoints close internally; no generic read component
is inserted. The source view is opened only once for both sides.

The incoming boundary is parent opaque work 81, the global allocator and
initial immutable source words. The outgoing boundary is child work 81
messages, the advanced allocator, the source declaration demand and final
source words. The parser's summary 76, opening request, normalized parent
work 81 and branch cursors 82 cancel internally. These are open raw-memory
histories, to be closed or continued by the eventual complete traversal.

| Component | IDs | Boolean rows per visit | Boolean terms |
|---|---:|---:|---:|
|Shared hash opening|1|107|453|
|Shared inline opening|1|100|420|
|Shared branch begin|1|33|127|
|Only selected child|1|142|529|
|First selected child|1|143|690|
|Middle selected child|1|144|851|
|Last selected child|1|143|690|
|Shared branch finish|1|0|0|

The eight physical bodies total 812 rows and 3,760 terms. The largest work
tuple is 37 words, below the existing 52-word Keccak receipt. Excluding node
hashing/parsing, k selected digits take k+3 visits: one opening, begin,
k children, finish. The parser still checks all 16 encoded fields once.
Each unselected cached field needs no traversal visit.

Actual matrix/permutation execution covered 125 accepted pipelines: hashed
and literal branches, all three roles, depths 0/1/31/63,1/2/3/8/16 selected
digits, independent opening requirement bits, and a short hashed root.
Twelve malformed jobs
were rejected, including repeated/decreasing digits, zero child count,
count mismatch, changed boundary suffixes, a short hashed non-root child,
and a wrong authenticated digest.
Boundary-suffix and noncanonical requirement failures are permutation
failures; they need not violate a local Boolean equation. Reported child
work and parent work were independently changed to check boundary rejection.
No new source tests or baseline Boolean proof integration are included.

## Definition 7. Other implemented stages

* [Single-side openings and exhausted extensions](Concrete-trie-side-open.md)
  replace one opaque cursor while preserving the other, or read an exhausted
  extension's actual child reference and require its opening to be a branch.
* [Distinct branch traversal](Concrete-trie-branch-pair.md) checks all sixteen
  fields of different old/new branch views, preserves every unselected
  reference, and emits selected child work. Its local cursor uses channel flag 83.
* [Maximal path jumps](Concrete-trie-jump.md) consume a fixed 1…64 nibbles in
  one work-to-work visit, using the [geometry](Concrete-trie-geometry.md)
  inline. Consumed path and selected-key heads are linked by actual ports.
* [Basic unchanged frontiers](Concrete-trie-frontier.md) close empty, equal
  opaque, shared-branch and shared-leaf cases with zero selected keys.
* [Mixed branch/path splitting](Concrete-trie-mixed-branch.md) projects virtual
  path heads and at most one actual branch onto sixteen child digits. Its
  local cursor uses channel flag 84; zero-key child work preserves untouched values.
* [Distinct leaf comparison](Concrete-trie-leaf-compare.md) binds both actual
  cached decoded values to the same port words, even when their original
  compact paths differ.
* [Extension-frontier comparison](Concrete-trie-extension-compare.md) binds
  both actual child references and opens that shared child as a branch.
* [Account terminals](Concrete-trie-account-value.md) bind raw address hashes,
  field ownership, lifecycle cleanup and code manifests, then delegate
  ordinary or discarded-account storage work.
* [Committed storage terminals](Concrete-trie-storage-value.md) authenticate
  the raw slot hash and initial/final current/original KV histories.
  [Discarded-account terminals](Concrete-trie-storage-discard.md) close final
  current storage without a persisted final map, under an owned role 2
  capability introduced by the account terminal after deriving final absence.

The focused executable export is `ExportTrieWork.lean`. It includes these
stages, node parsing, leaf decoding and their shared codecs. The ordinary
`ExportCircuits.lean` selection `trie-work` produces the same collection;
smaller selections expose each physical family separately.

## Definition 8. Remaining integration obligations

The [storage coordinator](Concrete-trie-storage-traversal.md) supplies complete
commit/discard routing and closes all of its internal histories. A complete
account/root implementation still needs account routing and root integration. The [account terminals](Concrete-trie-account-value.md)
bind actual account/lifecycle endpoints and delegate the account's storage
work. Positive selected counts cannot be closed by the zero-key identity
components. Extension-child
branch requirements remain live even outside selected paths. Root admission
must establish the context domains and prefix/suffix invariants. Complete
soundness and completeness statements remain those in the
[trie refinement target](Concrete-trie.md#definition-9-cost-and-refinement-targets).
