# One-sided node opening and exhausted extensions

These workers normalize [paired work](Concrete-trie-work.md#definition-3-work-message)
without splitting its selected key interval. Four open only the old or new
opaque cursor through the real node parser. Three resolve an exhausted
extension by reading its complete authenticated child reference inline.
They preserve the opposite cursor and work context; they do not authenticate
terminal KV values or a complete state transition.

## Definition 1. Work and physical input layout

Work81 is `[81,context20,oldCursor8,newCursor8]`. The context and cursor types
are defined in [work context](Concrete-trie-work.md#definition-1-work-context)
and [cursor](Concrete-trie-work.md#definition-2-cursor). The prefix is
right-aligned; HP paths and selected-key suffixes are left-aligned.

All four side openers have exactly45 physical inputs:

| Inputs | Meaning |
|---|---|
|0…19| Complete work context |
|20…27| Opposite cursor, preserved verbatim |
|28,29,30,31| Parser ticket, fresh view ID, encoded size, parser clock |
|32,33| Parsed node kind, HP path length |
|34…37| HP path4 |
|38,39| Value offset, value length |
|40…43| Complete original parser claim4 |
|44| Selected cursor's opening requirement |

The names are `trie_side_open_old_hash`, `trie_side_open_old_inline`,
`trie_side_open_new_hash`, and `trie_side_open_new_inline`. The existing
shared-opening38-input ABI is unchanged.

## Definition 2. Selected opaque reference and parser linkage

A selected hash cursor is `[1,0,0,requirement,digest4]`. An inline cursor is
`[2,0,size,requirement,payloadEVM4]`. Requirement bit0 demands a branch.
Hash bit1 permits a short root reference; inline has only bit0.
Canonical computed two/one-bit ports bind these actual requirement words.
Discarded private high bits cannot change the matched wire requirement.

The selected side emits the actual parser request12 or75 and consumes the
complete original summary76, including run, ticket, view, size, clock,
source kind, node kind, HP fields, value span and full claim. Hash claims
are low-first EVM digest limbs. Inline summary claims are LE byte carriers;
static byte/limb reversal reconstructs the cursor's left-aligned EVM payload.
A reused ticket cannot substitute a different claim.

Only the selected side's root bit permits hash size<32. The opposite side's
root/branch requirements are preserved and do not authorize this opening.
No allocator is present here: the actual parser obtains its fresh view from
the existing global allocator and binds it through summary76.

## Definition 3. Opened cursor and geometry

The selected parsed kind0/1/2/3 becomes cursor kind0/3/4/5. A nonempty cursor
retains the authenticated view ID and original HP path/length, with requirement0.
The actual empty parser supplies zero HP fields, so an empty result is the
canonical eight-word zero cursor, including handle0. Branch HP fields are
also zero through the linked real parser summary. No variable256-bit mask
is introduced to recreate those existing parser invariants.

The opening checks depth≤64, branch depth<64, extension path length strictly
less than64−depth, and leaf path length exactly64−depth. The actual parser
already establishes a nonempty extension path and canonical local syntax.
An expected-branch bit rejects every parsed kind except branch1.

The entire opposite cursor and every context field are preserved. Depth
uses a canonical seven-bit port; other context fields pass unchanged.
Canonical initial prefix, selected-key provenance, cursor typing and root-bit
provenance remain caller obligations. Opening does not compare an HP head to
a selected key: a mismatch may be a valid absence witness for later geometry.

## Definition 4. Exhausted-extension inputs

An exhausted extension cursor is exactly `[4,viewId,0,0,0,0,0,0]`.
Its path has already been consumed by a positive-count resource jump.
The normalizer directly reads field0's complete reference history:

`[78,viewId,0,0,referenceKind,inlineSize,payloadEVM4]`.

It sends the identical reference at timestamp1. No independent read service,
new allocation, hashing or raw memory access is inserted.

| Worker | Physical inputs |
|---|---|
| `trie_extension_exhaust_old` | Context0…19, other20…27, view28, reference kind29, size30, payload31…34:35 words |
| `trie_extension_exhaust_new` | Same35-word layout |
| `trie_extension_exhaust_shared` | Context0…19, shared view20, reference kind21, size22, payload23…26:27 words |

The shared receive requires BOTH exhausted cursors to have that same view ID.
It reads the single reference once. Different views use their own reference
histories through the one-sided cases. A complete witness must respect the
single0→1 read of each view's field0.

## Definition 5. Normalized child and progress

Reference kind must be1 or2; one XOR guard rejects empty0 and invalid3.
The canonical kind port and entire size/payload are matched to reference78.
The result is opaque `[referenceKind,0,inlineSize,1,payloadEVM4]` on each
selected side. The actual reference codec supplies hash size0 or canonical
inline size/padding. Requirement1 demands a branch and carries NO root bit.
Context, depth, prefix, counts and the other cursor remain unchanged.

This same-depth phase removes an exhausted extension. Its next opening must
produce a branch, rather than another extension, leaf or empty cursor. That
breaks a normalization/opening cycle at the same depth. Reaching exhaustion
from a positive HP path requires a jump that strictly increases depth.
Reference timestamps0→1 additionally prevent repeated cache consumption.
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

They total411 Boolean rows and1,725 terms, with no helper calls. Each has two
sends and two receives. Their largest tuple is37-word Work81, below the
existing52-word Keccak receipt. Parser/hash, jump and declaration costs are
separate actual visits; no baseline Boolean Keccak implementation is added.

Actual complete padded boundaries cover51 accepted executions and41 malformed
cases. They include all four openers, all three work roles, independent
requirements, short hashed roots, empty/branch/leaf/extension summaries,
opposite cursor kinds0…5, and open lazy85 metadata preservation. Changed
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
later branch work. False reference payloads leave unmatched78 records, and a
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
