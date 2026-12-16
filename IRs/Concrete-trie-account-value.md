# Terminal account binding and storage delegation

## Definition 1. Account terminal

An account terminal consumes paired account-trie work for one secure
address at depth 64. It authenticates the old and proposed new account
payloads, binds the execution's account/lifecycle histories, decides
whether the final World contains the account, and emits storage work.
It is a concrete PermCS component with finite Boolean matrix and ports.
It is not root admission or a claim of complete root acceptance.

`trieAccountValueWorkers` produces five components: empty/empty,
empty/leaf, leaf/empty, distinct leaves, and a shared leaf. The shared
case materializes one account payload; the distinct case checks UID
inequality and materializes two. These names describe World presence,
not whether the execution's raw final account fields are zero.

## Definition 2. Account work and address

The consumed message is `[81, context[20], oldCursor[8], newCursor[8]]`, with
context `[run, 1, scopeOwner3, generation, 64, prefix[4], 1, zero4, zero4]`.
Each cursor is empty 0 or `[5, UID, 0, 0, zero4]`. An actual named
`trie_hash_address(address3)` call binds `prefix4` to Keccak of the
20-byte big-endian address. Its actual distinguished Keccak permutation
receipt is required. No host hash is an authentication oracle.

`scopeOwner3` is preserved account-traversal context. It is not the raw
account address. The separately supplied address owns namespace 16/22
and the delegated storage context. Both top address limbs are canonical
32-bit computed port words. Generation is the transaction generation.

## Definition 3. Authenticated account payload

An account payload contains 64-bit nonce, 256-bit balance, storageRoot 256 and
codeHash 256. Each present account uses the original cached request

`[86, run, ticket, UID, size, clock, 0, 3, originalPathLength, path[4],`
`valueOffset,valueLength,claim4,1]`.

The existing buffer account decoder returns the matching decoded-leaf readiness (channel flag 80) with
clock+1 and declares typed history

`[79, UID, timestamp, 1, nonce, balance[4], storageRoot[4], codeHash[4]]`.

This component reads history 0→1. Metadata 85 and the real account RLP
codec bind the complete original cached request. It does not synthesize
76. Account payloads are too large to be inline trie nodes. Ready-clock
overflow is rejected. Original paths need not be terminal paths: the
incoming exhausted cursor retains its original authenticated UID.

For old absence, use nonce/balance 0, EmptyTrieRoot=Keccak(RLP(empty
string)), and codeHash=Keccak(empty). The stored hash is Keccak(empty)
even for absent accounts; external EXTCODEHASH separately masks its
dead-account result to zero. Existing empty accounts have existence 1;
absent accounts have existence 0. The terminal preserves this distinction.

## Definition 4. Field ownership and effective final fields

Namespace 16 keys 0,1,2 are balance, stored code hash, and metadata
`[nonce64, codeHandle64, codeSize64, exists]`. A three-bit mask selects
ownership of B,H,M, including all actual reads and writes of each field
throughout this execution. Require H⇒M.

Let old values B₀,H₀,N₀ be authenticated by [Definition 3](#definition-3-authenticated-account-payload),
with old presence p₀. Candidate final B,H,N,E are supplied by the new
account payload when it survives, or the raw-final block otherwise.
Define the effective final fields:

| Field | Equation |
|---|---|
| Bf | ownsB ? candidateB : B₀ |
| Hf | ownsH ? candidateH : H₀ |
| Nf | ownsM ? candidateN : N₀ |
| Ef | ownsM ? candidateE : p₀ |

For a surviving account, candidateE is literal 1. Omitted metadata does
not use handle/size hints in clearing or manifests. It also requires all
four final lifecycle bits to be zero. Owned empty-code metadata binds
handle 0, size 0 and Keccak(empty); normalization is bound through actual
79/16 ports, not a private unverified hash hint.

An owned field sends its authenticated initial record at timestamp 0 and
receives its actual execution endpoint. An omitted field forms an exact
timestamp-zero pair with the same value. That pair contributes zero and
authenticates no free final input. Balance/hash endpoint values already
derive their old values when omitted, so only the timestamp needs another
selector. Metadata nonce/existence are already derived; its final handle
and size select back to their initial values when omitted.

For a distinct surviving new account, its 79 history uses the SAME
computed Nf/Bf/Hf PortWords. A changed omitted World field therefore
fails the actual decoder history boundary, without an extra wide
equality predicate. Shared leaves use one authenticated tuple, so these
equalities are structural. StorageRoot is independently delegated.

This mask allows balance-only probes without code loading. Such a probe
can preserve an unknown code hash and nonce from the old authenticated
account while leaving all code metadata hints unused. Active metadata
histories cannot be closed by an omitted timestamp-zero noise pair.

## Definition 5. Lifecycle and final World presence

Namespace 22 keys 0…3 are C=created, D=destroyed, T=touched and R=sticky
RIPEMD-address touch. Each starts at zero; four supplied timestamps
close their actual Boolean final values. Require D⇒C. This is an invariant
of settled reachable endpoints under zero initialization, owned creation/
SELFDESTRUCT producers and LIFO rollback; it is not a property of arbitrary
typed KV assignments. C does not imply old absence: an admissible existing
empty creation target can acquire C. Root admission must initialize root
creation consistently with the same invariant.

With owned metadata, let Sf be its actual final code size. Define

`clear = D OR (ownsM AND (T OR R) AND Bf=0 AND Nf=0 AND Sf=0)`

`Pfinal = Ef AND NOT clear`.

The selected component's new-presence constant must equal Pfinal. When
metadata is omitted, lifecycle bits are zero and no size hint participates
in this decision. When balance is omitted, clearing uses authenticated B₀,
including an absent-final case. A free zero balance hint cannot delete an
untouched funded account.

Destroyed accounts can retain nonzero raw final nonce, balance, hash,
code handle/size and storage until World deletion. The raw namespace 16
endpoints close exactly as execution left them. No redundant clearing
writes are introduced. Empty-account clearing ignores storageRoot.

There is no root status selector. The caller supplies actual postrollback/
settlement endpoints. Ordinary markers roll back while sticky R survives,
so root failure can still delete an initially empty touched address 3.
The terminal does not execute rollback or authorize arbitrary sticky writes.

## Definition 6. Code manifest binding

For owned initial metadata of a present account, positive size reads
`[1, 7, handle, size, timestamp, digest[4]]` with actual digest from 79. A surviving
final account has the corresponding final read using Hf and its actual
metadata handle/size. Each read requires positive handle/size and strict
previous→next timestamps; multiple accounts may share a handle. Positive
size is the key, disjoint from delegation properties at key 0.

Empty code binds handle 0/size 0/Keccak(empty), without a manifest. No
hash-to-size converse is assumed: a positive-size manifest may have
Keccak(empty), zero, or any other authenticated digest. Deleted raw final
code needs no surviving-code manifest. Its execution endpoints still close.

Inactive manifest ports are BOTH `[1, 7, 0, 1, 0, zero4]`: a cancelling positive-key
pair with no authority, never a delegation-property key 0 digest. Inactive
read guards and timestamp hints do not participate in the public contract.
The implementation imports the published [CodeManifest helpers](https://github.com/morgana-gpt/zoltraak/blob/283f75330d2761475548417231f23eecbef77247/ZoltraakEVM/ZkEvm/Circuit/CodeManifest.lean#L18-L28).
The actual hashed loader uniquely declares manifests, with source-qualified
hash completion; scan-only initcode has no manifest.

## Definition 7. Delegated storage work

Emit one trie work (channel flag 81) at depth 0/prefix 0, owner=raw account address, generation
unchanged, with the supplied 32-bit selected-slot count and secure-key
range. When count is zero, output suffixes are canonical zero; unused
private suffix hints cannot alter that message.

For Pfinal=1, use role 0 with old storageRoot from old 79 (or known empty
cursor for old absence), and proposed new storageRoot from new 79. For
Pfinal=0, use role 2 with BOTH cursors equal to the authenticated initial
storage map. This authorizes the existing discard terminals to bind initial
values while closing arbitrary final current KV 11 values. Root admission
must never directly produce role 2.

Present roots use hash cursors with root permission 2, even if their digest
equals EmptyTrieRoot; this avoids a wide digest comparison. Old absence
has literal empty cursor 0. Creation C alone does not reset existing storage.

The work is emitted even for count 0: surviving old/new root equality remains
an actual frontier obligation. Slot count/range coverage, complete execution
history closure and public root binding remain whole-program obligations.

## Definition 8. Physical ABI

The common 33 inputs are:

| Indices | Meaning |
|---|---|
| 0 | run |
| 1–3 | account traversal scope three-limb owner |
| 4 | transaction generation |
| 5–7 | raw account address 3 |
| 8–11 | secure address four-limb prefix |
| 12 | B/H/M ownership bits |
| 13–15 | final KV 16 B/H/M timestamps |
| 16–19 | final lifecycle C/D/T/R timestamps |
| 20–23 | final lifecycle C/D/T/R bits |
| 24 | selected storage-slot count 32 |
| 25–28,29–32 | first/last selected secure-slot suffixes |

An initial or surviving-final code block is
`[handle, size, manifestPreviousTS, manifestNextTS]` (four words).
An absent-final raw block is `[balance[4], hash[4], nonce, handle, size, exists]`
(twelve words). A present account block is
`[UID, ticket, size, clock, originalPathLength, path[4], valueOffset, valueLength,`
`claim4,nonce,balance4,storageRoot4,codeHash4]` (28 words).

After common 33, append initial code if old-present, final code if
new-present, raw-final if new-absent, then old/new account blocks. Shared
leaves append one block. All fields have 64-bit carriers; narrow public
fields are canonical computed port words. Discarded private high bits and
inactive hints do not change authenticated public fields.

## Definition 9. Concrete costs

| Component | Inputs | Witness words | Boolean rows | Terms | Sends | Receives |
|---|---:|---:|---:|---:|---:|---:|
| trie_account_value_empty_empty | 45 | 79 | 2158 | 7969 | 9 | 8 |
| trie_account_value_empty_leaf | 65 | 110 | 2867 | 10533 | 12 | 11 |
| trie_account_value_leaf_empty | 77 | 128 | 3254 | 13241 | 12 | 11 |
| trie_account_value_distinct_leaf_leaf | 97 | 160 | 4026 | 16508 | 15 | 14 |
| trie_account_value_shared_leaf_leaf | 69 | 117 | 3064 | 11711 | 13 | 12 |

Total local cost is 15,369 Boolean rows and 59,962 terms. Removing redundant
whole-field endpoint selects saved 5,184 rows. The largest local tuple is
37 words; the library's existing native 52-word maximum remains unchanged.
Each component calls the actual secure-address hash once. Parser/account
codec visits, code hashing, storage traversal and distinguished native
permutations are additional backend costs. They are not included as free
work in this table. Mask/manifest selection remains a concrete efficiency
review item; no opaque semantic predicate replaces any of these operations.

## Definition 10. Executable validation and remaining boundaries

The Lean module builds. Temporary executions compile actual component
matrices and witness recipes, validate native receipts and close the full
resource equation with tuples padded to the common width. Sixteen positive
cases close 399 actual visits, including 20 real account RLP decodes,
16 secure-address hashes, three secure-slot hashes and 45 distinguished
Keccak permutations. Three real hashed code loaders supply manifests;
one reused handle is read through a strict 0→10→20 history.

The cases cover all five components and all six admissible field masks,
shared/distinct leaves, absent-to-funded promotion, untouched present-empty
preservation, sticky-only deletion at address 3, ignored inactive code hints,
and canonical zero-slot suffixes despite arbitrary unused private hints.
An omitted balance of zero can clear despite an ignored nonzero hint;
an omitted authenticated balance 7 cannot be replaced by a free zero hint.

Three cases additionally consume the delegated storage work through the
actual storage components: a role 0 value update, a role 2 discard with
nonzero raw final nonce/balance/code, and role 2 initial-absence/default-zero
storage. The latter two authenticate the initial storage while closing
different current KV 11 values. Remaining zero-slot trie work (channel flag 81) messages are
explicit outgoing obligations; their frontier closure is not silently
assumed to have happened inside the account terminal.

Eighteen malformed cases reject. Local guards reject omitted-B/free-zero
deletion of balance 7, omitted-metadata deletion/lifecycle, H without M,
D without C, untouched empty-account deletion, distinct UID aliasing and
sticky deletion of a funded address 3. Complete resource boundaries reject
omitted surviving balance/hash/nonce drift through actual 79, false empty-
code hash associations, nonzero public empty-code handles, wrong secure
address or Work role, wrong positive-code handles, and a forked manifest
history. Wrong private hints may be ignored or fail a receipt/resource
boundary; these are not all claimed to be local Boolean rejections.

Namespace 16/22 and storage 11/15 execution endpoints are explicit input/
output boundaries of these executions. They are not fabricated access
components or host-authenticated state. Root transaction admission, actual
settlement/rollback ownership, complete selected-key coverage, root closure,
public SourceRootBefore/After binding and a general refinement theorem
remain separate work. No proof or source-test files are added.

Temporary artifacts outside the source tree:

- `/tmp/evm-trie-account-value-workers.json`: five new definitions.
- `/tmp/evm-trie-account-value-linked.json`: actual focused backend program.
- `/tmp/evm-trie-account-value-decoders.json`: source-exported cached decoders.
- `/tmp/evm-trie-account-value-costs.csv`: five-component compiler costs.
- `/tmp/evm-trie-account-value-report.json`: positive/negative boundary evidence.
- `/tmp/evm-trie-account-value-frames.json`: all 399 positive execution frames.
