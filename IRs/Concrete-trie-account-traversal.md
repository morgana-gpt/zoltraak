# Executable account traversal with nested storage

`trie-accounts` constructs witnesses for the existing concrete PermCS account
and storage components. It starts from paired account-root work, binds selected
accounts to actual execution endpoints, and consumes every storage obligation
emitted by an account terminal. Node buffers, caches and child work close inside
this subprogram. Code manifests have an explicit before/after interface to their
genuine producers; public root admission, EVM execution and warm/transient
admission remain separate callers.

A component is a fixed matrix and its ports; a visit is one instance; a family
is a collection. The shared Rust engine supplies host routing advice, not a new
IR or constraint abstraction. No Lean matrix, message ABI or component ID changes.

## Definition 1. Account-root work

The incoming [trie work (channel flag 81)](Concrete-trie-work.md#definition-3-work-message) has
`[81, context[20], oldCursor[8], newCursor[8]]`, role 1, depth 0 and prefix 0. The context
contains run, scopeOwner 3, generation, selected-address count and the sorted
first/last secure-address suffixes. `scopeOwner` identifies this account-trie
scope; it is not the raw account address used by account/storage KV records.

Both root cursors are `[1, 0, 0, 2, digest[4]]`. Digests, balances and storage values
are EVM 256-bit word limbs, low limb first. Each raw address has three limbs and a
canonical 32-bit top limb. The actual `trie_hash_address` call hashes its 20
big-endian bytes; the input key is not a private trusted hash.

The [account terminals](Concrete-trie-account-value.md) consume exhausted
account leaf/empty cursors at depth 64. Their authenticated account payload is
64-bit nonce, 256-bit balance, storageRoot 256 and codeHash 256. The real account RLP codec,
original parser leaf-view metadata (channel flag 85) and cached-leaf request (channel flag 86)→80/79 flow bind those fields.

## Definition 2. Exact resource boundary

The input boundary is:

- One account-root trie work (channel flag 81) and global allocator `[27, nextOwner]`.
- Actual final namespace 16 endpoints for the explicitly owned B/H/M fields.
- All four actual final lifecycle 22 records for each selected address.
- Actual final current 11 and original 15 endpoints for its selected raw slots.
- One genuine readonly manifest-before record for each used code handle.

The output boundary is:

- The advanced global allocator.
- Authenticated initial timestamp 0 namespace 16 records for owned fields only.
- Initial zero-valued lifecycle 22 records.
- Initial timestamp 0 current 11/original 15 records from the old storage trie.
- The same manifest values at their advanced readonly timestamps.

No storage trie work (channel flag 81), raw 20 word, declaration demand, parsed-reference history (channel flag 78), leaf-view metadata (channel flag 85),
86 request, decoded-leaf readiness (channel flag 80) or decoded-value history (channel flag 79) history escapes. A zero selected-slot count is
still a real storage-frontier obligation and must close. Omitted 16 fields are
internal exact pairs; the coordinator does not advertise their private K/S
hints as authenticated outputs.

Account/lifecycle records are
`[1, namespace, address[3], generation, key, 0, 0, 0, timestamp, value[4]]`.
Storage records are
`[1, namespace, address[3], generation, rawSlot[4], timestamp, value[4]]`.
The actual address, not scopeOwner, owns those records and its nested storage.

## Definition 3. Job and maintained API

Run `evm-components CIRCUITS.json trie-accounts JOB.json`.
`trie_accounts::{execute,execute_json}` return actual frames and an
`AccountTraversalReport`; `validate`, `report_json`, `initial_boundary` and
`final_boundary` expose/check the resulting interface.

| Job field | Meaning |
|---|---|
| `run`, `scope_owner`, `generation`, `next_owner` | Account scope and incoming allocator |
| `old_root`, `new_root` | Claimed account-trie root digests 4 |
| `nodes` | Shared bounded hashed-node preimage pool: `digest4,bytes` |
| `accounts` | Selected account endpoint descriptions below |
| `manifests` | Genuine manifest-before endpoints; defaults to an empty pool |

Each account has:

| Field | Meaning |
|---|---|
| `address` | Raw address 3 |
| `fields.balance` | Optional `{timestamp,value4}` endpoint for 16/key 0 |
| `fields.code_hash` | Optional endpoint for 16/key 1 |
| `fields.metadata` | Optional endpoint for 16/key 2: `[nonce, handle, size, exists]` |
| `lifecycle` | Four `{timestamp,value}` entries, C/D/T/R, each value 0 or 1 |
| `initial_code` | Explicit `{handle,size}` when initial present metadata is owned |
| `slots` | Existing `StorageSlotEndpoint` descriptions, possibly empty |

The B/H/M ownership mask is determined by which optional field endpoints are
present. H requires M. It includes actual reads/writes of those fields; the
caller must cover the execution's resource histories. Balance-only and
storage-only probes can omit metadata and avoid code-image loading.

Duplicate raw addresses or slots within one account reject. Actual secure-key
collisions within a selected account/slot set reject; completeness excludes
those collisions. The same raw slot across different accounts is valid.
Hashed preimages are bounded 1…532 bytes; inline references retain the existing
1…31-byte domain. Equal opaque untouched frontiers need no supplied preimage.

## Definition 4. Shared routing and cached pure calls

`trie_traversal.rs` contains the extracted host-only source/view/preimage,
opening, frontier, jump, split, normalizer and declaration machinery. The
existing `trie-storage` public job/report/CLI stay unchanged. Its storage
terminal binding is reused by the account callback; the engine is not copied.

All routing uses the existing shared/pair/mixed components. Work role 1 chooses
the account decoder; roles 0/2 choose the storage decoder. Original node summary (channel flag 76) is never
synthesized. `decode_parsed_open` extends the actual parser execution and
continues its latest raw histories and original 85 promise.

Each selected address/slot is hashed by an actual named pure-component
execution. Those complete frames are cached and reused at the matching
terminal call, checking target, arguments and result arity. No hash advice is
an oracle, and no duplicate helper execution is inserted into the proof.

The account callback executes its actual `trie_account_value_*` case, takes
the emitted storage trie work (channel flag 81) verbatim and returns it to this same engine. The
allocator, parser tickets, immutable views and frame set remain shared. Literal
empty roots are preserved: old account absence emits cursor 0 rather than a
host replacement with a guessed hashed empty root.

Survival emits role 0, with old/new storage roots from actual 79. Final absence
emits role 2, with the authenticated initial map on both sides. The existing
[discard terminal](Concrete-trie-storage-discard.md) closes arbitrary actual
final-current 11 while original 15 still binds the old value. Only that actual
account terminal authorizes role 2; this API adds no public discard admission.

For selected-slot count 0, equal opaque roots close by their actual frontier
component. Literal-empty versus hashed empty storage opens the real RLP-empty
node before closing. A changed nonempty storage map with no selected slots
leaves a failed frontier; the coordinator cannot drop that work.

## Definition 5. Explicit code identities and manifest timeline

Owned initial metadata of a present account requires `initial_code`. Empty
code is explicitly handle 0/size 0. A positive image has positive handle/size
and requires the real readonly manifest. Final K/S are taken from the actual
owned final metadata endpoint. No handle/size is inferred solely from HEmpty.
A positive-size image remains a positive manifest read regardless of its digest.

A supplied manifest endpoint is `{handle,size,timestamp,digest4}` and denotes
`[1, 7, handle, size, timestamp, digest[4]]`. One immutable handle has one pool entry.
For every active old/surviving-final read, the coordinator advances its current
stamp by one with checked arithmetic. Multiple accounts and two reads in one
account therefore serialize, e.g.0→1→2→3→4. The report exposes one before
record and one advanced same-value record per used handle. Unused pool entries
supply no resource claim. Empty/deleted final code and omitted metadata create
no active manifest read.

These before records must come from genuine
[hashed code loading](Concrete-code-manifest.md). The account coordinator does
not declare them, erase the advanced records or consume code-loading completion (channel flag 40) again.
The general code-auth interface is OPEN until composed with actual native
hash/scanner/declaration executions and their real code client. That
composition is required for the complete top-level goal. Empty/absent accounts
retain stored H=Keccak(empty); external EXTCODEHASH's dead result 0 is separate.

## Definition 6. Lifecycle and retained raw endpoints

The existing account terminal checks the field mask, D⇒C, lifecycle/metadata
ownership, code normalization and final World presence. It binds the actual
postsettlement endpoint records; the coordinator adds no host semantic guard
in place of those matrices.

Deletion does not require raw final nonce, code handle/size, code hash, balance
or current storage to be erased. They close as execution left them. Only the
proposed World presence changes. Surviving code uses its active final manifest;
deleted raw code does not acquire a redundant surviving-code proof.

## Definition 7. Concrete execution evidence and costs

No component, row or term is added. All account, storage and parser matrices
are the published components, and the maximum tuple remains 52 words. Full 822
execution accepts 25 nested cases and rejects 15 malformed cases:6,284 visits
and 348 native Keccak-f visits. The storage 64/11 suite also passes unchanged
after extraction. These are actual matrix/native-receipt/permutation checks,
not source tests or refinement proofs.

Cases cover all five account terminal forms, multiple accounts with nested
multi-key storage, eight random nested updates, shared positive code images,
nonce-only metadata, balance-only and storage-only ownership, creation,
clearing/discard, retained raw positive code on deletion, literal/hashed-empty
zero-slot closure and unchanged zero-address-selection work.

| Case | Accounts | Slots | Visits | Native F | Manifest reads | Boolean rows across visits |
|---|---:|---:|---:|---:|---:|---:|
| Owned code/nonce/balance update |1|0|31|3|2|31,808|
| Balance-only, no code binding |1|0|31|3|0|31,808|
| Nested storage insertion |1|1|134|8|0|82,979|
| Create account with empty storage |1|0|36|4|0|25,715|
| Delete, retain raw positive code |1|1|43|5|0|30,641|
| Two accounts share an image |2|0|164|8|4|109,041|
| Three accounts, nested storage |3|6|639|32|0|355,241|
| Shared leaf with owned code |1|0|18|2|2|17,336|

Native F count is checked against selected-address count + selected-slot count
+ Σ(floor(encodedNodeSize/136)+1) over opened hashed views. Inline views add none.

An additional actual producer composition runs direct code loading, its
source-qualified native slice hash and real manifest declaration, then the
owned account trace reads the image 0→2. It closes 39 visits/4 native F with no
manifest endpoints left. code-loading completion (channel flag 40) remains one explicit code-client output.
This demonstrates the interface with real producer frames; it does not make
all future account jobs self-authenticating without those producers.

Malformed cases include altered final balance/storage 11/original 15, changed
omitted fields, wrong/missing manifest hash/size/handle, missing initial code,
timestamp wrap, invalid ownership/lifecycle, duplicate addresses and a changed
storage root with zero selected slots. Root/final-resource/manifest report
mutations also fail validation. Account/root claims, endpoint coverage, EVM
execution, settlement reachability, public root acceptance, warm/transient
admission, cryptographic assumptions and general refinement proofs remain
external obligations.

Artifacts: `/tmp/evm-trie-account-coordinator-report.json`,
`/tmp/evm-trie-account-coordinator-frames.json`,
`/tmp/evm-trie-account-coordinator-costs.csv`, and
`/tmp/evm-trie-account-code-loader-report.json` / `-frames.json`.
The maintained source is `trie-accounts`; harnesses/fixture jobs stay in `/tmp`.
