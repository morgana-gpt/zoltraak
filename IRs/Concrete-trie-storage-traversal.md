# Executable paired storage traversal

The `trie-storage` witness coordinator executes the existing concrete PermCS
components from an opaque pair of storage roots through actual KV endpoints.
It closes node buffers, reference caches, lazy leaf metadata and typed values
inside that traversal. It adds no matrix, component ID, generic resource
service, source test or semantic proof. A component is its fixed matrix and
ports; a visit is one instance; a family is a collection of components.

## Definition 1. Root work and external boundary

[Work81](Concrete-trie-work.md#definition-3-work-message) is
`[81,context20,oldCursor8,newCursor8]`. This coordinator starts at depth0,
prefix0, with role0 for committed storage or role2 for conditional discard.
Both initial cursors are `[1,0,0,2,rootDigest4]`: opaque hashed roots whose
root bit permits a short encoded root. Digests and all EVM values use four
64-bit limbs, low limb first. Empty storage is the trie root Keccak(`80`),
where `80` is the one-byte RLP empty value, not the empty-code digest.

Let K be the distinct selected raw slots. The input boundary is ONLY:

- The root Work81, with count |K| and the sorted first/last secure-key suffixes.
- The global allocator `[27,nextOwner]`.
- The actual execution-final current records11 and original records15 for K.

The output boundary is ONLY the advanced allocator and initial timestamp0
records11/15 for those same raw slots. An actual KV record is
`[1,namespace,owner3,generation,rawSlot4,timestamp,value4]`.
Every original15 value equals the old authenticated trie value. Committed
final11 values equal the proposed new trie values. The initial11 and initial15
values are obtained from actual terminal sends, not copied from private
endpoint guesses. A missing old leaf supplies zero.

All requests12/75, completions11, parser73/74/76/77, loops82/83/84,
reference78, metadata85, requests86, Ready80, typed79 and raw-memory20
histories close internally. No child Work81 or declaration demand escapes.
The root Work81 and final VM endpoints are incoming capabilities; their
production by account/EVM/root components remains outside this coordinator.

## Definition 2. Job and public Rust API

`src/programs/evm/trie_storage.rs` exposes `execute`, `execute_json`,
`StorageTraversalExecution::validate`, `report_json`, and the report's
`initial_boundary`/`final_boundary` methods. The command is:

`evm-components CIRCUITS.json trie-storage JOB.json`

The job fields are:

| Field | Meaning |
|---|---|
| `mode` | `commit` by default, or explicitly `discard` |
| `run` | Work/parser run identifier |
| `owner` | Three limbs of the160-bit storage-account address |
| `generation` | Existing transaction-scoped storage generation |
| `next_owner` | Current nonzero global27 allocator value |
| `old_root`, `new_root` | Four EVM digest limbs each |
| `nodes` | Hashed-node preimages: each has `digest` and encoded byte array `bytes` |
| `slots` | Selected execution endpoint descriptions below |

Each selected slot contains `slot`, `current_value`, `original_value`
(four limbs each), plus `current_timestamp` and `original_timestamp`.
The owner/generation apply to every endpoint. Duplicate raw slots reject.
Distinct raw slots with identical secure hashes also reject; supported
completeness therefore excludes actual Keccak collisions among selected keys.

The preimage pool need include only nodes actually opened. Equal opaque
unselected frontiers can close without their preimages. Repeated identical
entries deduplicate; different preimages for one claimed digest reject rather
than choosing a trusted interpretation. Each opened hash is checked by the
actual bounded node-hash service, with native Keccak-f frames. Inline children
come directly from their authenticated reference payload; no pool entry or
RAM materialization is introduced. Encoded nodes obey the existing1…532-byte
parser domain, and inline nodes the existing1…31-byte domain.

The report contains the root work, allocator endpoints, final/current and
initial/original KV records, original parser summaries with latest raw words,
and actual component visit counts. Validation checks local matrices, the
complete padded permutation boundary, endpoint identity/count/uniqueness,
original76 provenance, typed79 presence and final raw declaration footprints.
Diagnostic summaries are checked against the actual original parser messages.

## Definition 3. Routing advice and component execution

Routing is host advice, not a new semantic constraint. Small bounded RLP/HP
inspection chooses a parser/cache plan; the actual parser checks syntax,
claimed hashes, lengths, paths, extents and child references independently.
The coordinator then uses these existing families:

- Equal opaque heads open once through shared opening. Different heads use
  one-sided opening, preserving the other cursor in the actual work packet.
- A shared branch visits only selected fields through sparse shared splitting.
  Two distinct branches use paired splitting, checking all16 fields.
- At most one branch, or divergent compact/selected heads, uses mixed splitting.
  Untouched nonempty paired projections produce zero-key work for comparison.
- A maximal common compact/selected prefix uses the corresponding fixed
  `trie_jump_1`…`trie_jump_64` component. There is no emulated call stack.
- Exhausted extensions use the existing inline reference normalizers. A shared
  view reads its child once. The resulting expected-branch requirement forces
  an actual branch opening rather than an opaque equality shortcut.
- Zero-key frontiers use actual empty/hash/inline/shared-view equality,
  distinct virtual-leaf comparison, or extension equality with real child
  branch lookahead. Changes outside the selected keys cannot be dropped.
- Depth64/count1 work uses the actual committed/discard storage terminal and
  its named secure-slot hash receipt.

Selected slots are sorted by the outputs of actual `trie_hash_slot` executions.
Those complete executions are retained and reused by `Program::run_with` at
the matching terminal call. Target, raw-slot arguments and result arity must
match; every cached slot call must be consumed once. Native frames are not
regenerated for the terminal, and private routing values are not hash oracles.

Branch reference closing stamps reflect actual visits: shared branches mark
only selected fields1, paired/mixed branches mark all visited fields1, and
lookahead-only branches leave their fields0. These choices are advice checked
by whole reference-history matching. Digits/counts/prefixes remain the concrete
component ports; the host cannot certify them by assertion.

## Definition 4. Parsed leaf reuse and declarations

The new `trie_leaf::decode_parsed_open` extends an actual open
`NodeParseExecution`. It validates that execution, retains its original85
record, latest raw timestamps, allocator history and frames, then runs the
existing concrete leaf decoder. It neither reruns the parser nor synthesizes
76. The original `trie-leaf` APIs call this same helper, retaining their ABI.

Cached mode requires the parser's actual85 closing promise1; direct mode
requires0. Codec frames are reused at the checked actual call. The decoder
consumes original metadata85, receives the distinct full86 request and emits
80/79. The original76 remains available only to the real work opener.
Terminal/equality components provide86 and consume80 plus79 at0→1.

A shared leaf that is not selected can close by view/path equality without
value decoding. Distinct preserved leaves after path compression use actual
decoded values and original metadata, so a virtual length63 path can be
compared to a freshly opened length63 path whose original node encoding differs.
A wrong coordinated86/80 claim still leaves the parser's original85 unmatched.

After traversal, actual node declaration components close each raw buffer
at its latest parser/decoder timestamps. Only real read words are declared;
inactive source slots cancel as exact pairs. Global27 allocates each view
once; each fresh namespace20 buffer has its own initial clock domain. No
per-run allocator, buffer reuse or independent read/write component is added.

## Definition 5. Explicit discard mode

Discard requires `old_root == new_root` and recurses over that same initial
map. It uses role2 throughout and the existing
[discard terminals](Concrete-trie-storage-discard.md), not relabeled role0
matrices. Their common input19 appends the arbitrary actual final-current
value after the committed terminal's common15; a present initial leaf adds
the existing20-word metadata/value block. Original15 still binds the old value.

A discarded account's final-current11 values may differ arbitrarily from the
initial map, because persistence of that map is being discarded. This does
not authorize account removal. Only the enclosing owned account-removal
terminal may provide role2 Work81; ordinary public root admission must not
mint that capability. The CLI builds advice for such an incoming boundary,
not a new public discard admission path. A distinct proposed new root in
this mode rejects.

## Definition 6. Actual execution and costs

The source adds zero components, rows or terms and changes no message ABI.
The existing catalogue's maximum52-word tuple remains unchanged. The focused
program contains283 existing Lean definitions plus the existing Rust builtins;
the final replay also uses the full822-component account/root table.

Four initial complete narrow/wide insertion/deletion traces preserve an
untouched leaf A while inserting/deleting B with a different first secure
nibble. They combine actual old/new parsers, mixed84, distinct zero-key leaf
comparison, jump63, storage terminal, native slot hash and all declarations.
Each uses104 visits and5 native Keccak-f visits. Their only outer endpoints
are exactly those in Definition1. Ten malformed variants reject, including
omitting/changing A, coordinated metadata claims, and incorrect11/15 values.

The permanent coordinator accepts64 complete cases and rejects11 malformed
jobs on both focused and full tables. Cases include24 random multi-key map
changes, up to32 selected slots, empty/present/absent paths, shared sparse and
distinct paired branches, extension expansion/collapse, shared/distinct
zero-extension branch lookahead, actual inline leaves reached through a
feasible32-bit secure-prefix coincidence, and five discard profiles. The deep-inline fixture uses two genuine raw
slots with equal first32 secure-key bits and different complete digests;
its shared-read case checks both actual slot-hash receipts. It is a prefix
coincidence, not an assumption of a full Keccak collision. Actual full822
replay totals17,537 component visits and1,010 native Keccak-f visits.
No Boolean Keccak permutation implementation is added.

| Representative case | Selected slots | Parsed views | Visits | Native F | Boolean rows across visits |
|---|---:|---:|---:|---:|---:|
| Insert/delete B, preserve A |1|4|104|5|51,171|
| Shared map,32 selected slots |32|46|1,216|83|627,023|
| Expand above untouched extension |1|5|145|7|71,703|
| Shared untouched extension lookahead |1|2|78|4|34,563|
| Deep inline-leaf update |1|6|147|5|69,589|
| Discard four selected initial slots |4|6|132|11|67,282|

These are concrete visit costs, not a proved asymptotic resource bound. Every
accepted case additionally checks native F count = selected-slot count plus
Σ(floor(encodedNodeSize/136)+1) over opened hashed views. Inline views add none.

Negative jobs include altered final11/original15, an unselected changed leaf,
missing/wrong preimages, ambiguous claimed-digest preimages, duplicate slots,
owner/allocator bounds and a distinct proposed discard root. Root-work and
final-KV report mutations also fail validation. These checks do not establish
EVM execution, account authentication, public root admission, removal policy,
cryptographic collision resistance or general refinement/completeness proofs.
They establish executable concrete subprogram boundaries for that later work.

Artifacts are `/tmp/evm-trie-storage-traversal-focused.json`,
`/tmp/evm-trie-storage-traversal-initial-report.json`,
`/tmp/evm-trie-storage-coordinator-report.json`,
`/tmp/evm-trie-storage-coordinator-frames.json`, and
`/tmp/evm-trie-storage-coordinator-costs.csv`. Temporary harnesses and fixture
jobs remain outside source. The permanent CLI/module are the maintained path.
