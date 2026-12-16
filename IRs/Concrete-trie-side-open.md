# One-sided node opening and exhausted extensions

These components normalize [paired work](Concrete-trie-work.md#definition-3-work-message)
without splitting its selected key interval. Four open only the old or new
opaque cursor through the real node parser. Three resolve an exhausted
extension by reading its complete authenticated child reference inline.
They preserve the opposite cursor and work context; they do not authenticate
terminal KV values or a complete state transition.

## Definition 1. Work and physical input layout

trie work (channel flag 81) is `[81, context[20], oldCursor[8], newCursor[8]]`. The context and cursor types
are defined in [work context](Concrete-trie-work.md#definition-1-work-context)
and [cursor](Concrete-trie-work.md#definition-2-cursor). The prefix is
right-aligned; HP paths and selected-key suffixes are left-aligned.

All four side openers have exactly 45 physical inputs:

| Inputs | Meaning |
|---|---|
|0…19| Complete work context |
|20…27| Opposite cursor, preserved verbatim |
|28,29,30,31| Parser ticket, fresh view ID, encoded size, parser clock |
|32,33| Parsed node kind, HP path length |
|34…37| HP four-limb path |
|38,39| Value offset, value length |
|40…43| Complete original parser four-limb claim |
|44| Selected cursor's opening requirement |

The names are `trie_side_open_old_hash`, `trie_side_open_old_inline`,
`trie_side_open_new_hash`, and `trie_side_open_new_inline`. The existing
shared-opening 38-input ABI is unchanged.

## Definition 2. Selected opaque reference and parser linkage

A selected hash cursor is `[1, 0, 0, requirement, digest[4]]`. An inline cursor is
`[2, 0, size, requirement, payloadEVM4]`. Requirement bit 0 demands a branch.
Hash bit 1 permits a short root reference; inline has only bit 0.
Canonical computed two/one-bit ports bind these actual requirement words.
Discarded private high bits cannot change the matched wire requirement.

The selected side emits the actual parser request 12 or 75 and consumes the
complete original node summary (channel flag 76), including run, ticket, view, size, clock,
source kind, node kind, HP fields, value span and full claim. Hash claims
are low-first EVM digest limbs. Inline summary claims are LE byte carriers;
static byte/limb reversal reconstructs the cursor's left-aligned EVM payload.
A reused ticket cannot substitute a different claim.

Only the selected side's root bit permits hash size<32. The opposite side's
root/branch requirements are preserved and do not authorize this opening.
No allocator is present here: the actual parser obtains its fresh view from
the existing global allocator and binds it through node summary (channel flag 76).

## Definition 3. Opened cursor and geometry

The selected parsed kind 0/1/2/3 becomes cursor kind 0/3/4/5. A nonempty cursor
retains the authenticated view ID and original HP path/length, with requirement 0.
The actual empty parser supplies zero HP fields, so an empty result is the
canonical eight-word zero cursor, including handle 0. Branch HP fields are
also zero through the linked real parser summary. No variable 256-bit mask
is introduced to recreate those existing parser invariants.

The opening checks depth≤64, branch depth<64, extension path length strictly
less than 64−depth, and leaf path length exactly 64−depth. The actual parser
already establishes a nonempty extension path and canonical local syntax.
An expected-branch bit rejects every parsed kind except branch 1.

The entire opposite cursor and every context field are preserved. Depth
uses a canonical seven-bit port; other context fields pass unchanged.
Canonical initial prefix, selected-key provenance, cursor typing and root-bit
provenance remain caller obligations. Opening does not compare an HP head to
a selected key: a mismatch may be a valid absence witness for later geometry.

## Definition 4. Exhausted-extension inputs

An exhausted extension cursor is exactly `[4, viewId, 0, 0, 0, 0, 0, 0]`.
Its path has already been consumed by a positive-count resource jump.
The normalizer directly reads field 0's complete reference history:

`[78, viewId, 0, 0, referenceKind, inlineSize, payloadEVM4]`.

It sends the identical reference at timestamp 1. No independent read service,
new allocation, hashing or raw memory access is inserted.

| Component | Physical inputs |
|---|---|
| `trie_extension_exhaust_old` | Context 0…19, other 20…27, view 28, reference kind 29, size 30, payload 31…34:35 words |
| `trie_extension_exhaust_new` | Same 35-word layout |
| `trie_extension_exhaust_shared` | Context 0…19, shared view 20, reference kind 21, size 22, payload 23…26:27 words |

The shared receive requires BOTH exhausted cursors to have that same view ID.
It reads the single reference once. Different views use their own reference
histories through the one-sided cases. A complete witness must respect the
single 0→1 read of each view's field 0.

## Definition 5. Normalized child and progress

Reference kind must be 1 or 2; one XOR guard rejects empty 0 and invalid 3.
The canonical kind port and entire size/payload are matched to parsed-reference history (channel flag 78).
The result is opaque `[referenceKind, 0, inlineSize, 1, payloadEVM4]` on each
selected side. The actual reference codec supplies hash size 0 or canonical
inline size/padding. Requirement 1 demands a branch and carries NO root bit.
Context, depth, prefix, counts and the other cursor remain unchanged.

This same-depth phase removes an exhausted extension. Its next opening must
produce a branch, rather than another extension, leaf or empty cursor. That
breaks a normalization/opening cycle at the same depth. Reaching exhaustion
from a positive HP path requires a jump that strictly increases depth.
Reference timestamps 0→1 additionally prevent repeated cache consumption.
Counts are neither created nor repartitioned here. Remaining branch work is
an outgoing obligation; these stages do not prove terminal state authentication.

## Definition 6. Costs and execution evidence

`trieSideOpenWorkers` exports exactly seven matrices:

| Body | IDs | Rows each | Terms each | Witness words |
|---|---:|---:|---:|---:|
| Old/new hash opener |2|105|444|47|
| Old/new inline opener |2|99|414|47|
| Old/new exhausted extension |2|1|3|35|
| Shared exhausted extension |1|1|3|27|

They total 411 Boolean rows and 1,725 terms, with no helper calls. Each has two
sends and two receives. Their largest tuple is 37-word trie work (channel flag 81), below the
existing 52-word Keccak receipt. Parser/hash, jump and declaration costs are
separate actual visits; no baseline Boolean Keccak implementation is added.

Actual complete padded boundaries cover 51 accepted executions and 41 malformed
cases. They include all four openers, all three work roles, independent
requirements, short hashed roots, empty/branch/leaf/extension summaries,
opposite cursor kinds 0…5, and open lazy 85 metadata preservation. Changed
returned prefixes/opposite cursors fail the actual permutation boundary.
Malformed depth/path/requirements, wrong hashes, changed summary clock/claim,
noncanonical RLP/HP prefixes and non-branch extension children reject.
Canonical wire failures need not violate a local Boolean equation.

Three full traces compose a real parser, old/new/shared opener, the actual
[published resource jump](https://github.com/morgana-gpt/zoltraak/blob/f6fdd8a373b4aa74f45ce7d4184db3d6e6951286/ZoltraakEVM/ZkEvm/Circuit/TrieJump.lean#L72-L90),
normalizer and actual required-branch opening. The one-sided cases read one
extension cache; the shared case reads that cache once for both cursors.
Parent raw declarations close at their latest parser timestamps. The child
branch cache's current/future records remain explicit boundary resources for
later branch work. False reference payloads leave unmatched 78 records, and a
non-exhausted path cannot match the normalizer's zero-length/path input.
No fake parser fact, generic read component, source test or proof was added.

Artifacts are `/tmp/evm-trie-side-open-workers.json`,
`/tmp/evm-trie-side-open-costs.csv`, `/tmp/evm-trie-side-open-report.json`
and selected traces `/tmp/evm-trie-side-open-frames.json`. The temporary linked
parser/jump program is `/tmp/evm-trie-side-open-jump-linked.json`.

The refinement target states that, under authenticated cursor/cache and
context invariants, each opening replaces exactly its selected opaque view
with the real parsed view, and each normalization replaces exactly an
exhausted extension with its authenticated branch-required child. Completeness
constructs these bounded resource visits with fresh parser views and owned
cache endpoints. Full selected-row authentication, root admission, paired
count conservation and cryptographic soundness remain separate obligations.
