# Conditional storage binding for a final absent account

These two terminal components authenticate the initial storage map and close
the actual execution-storage histories when that account is absent from the
final world state. They accept an arbitrary final current-storage value,
because no final persisted storage map is proposed for that absent account.
They reuse the published
[storage-value packets](Concrete-trie-storage-value.md) and add no KV service,
new history namespace, materialization layer or account-deletion predicate.

## Definition 1. Role 2 authorization boundary

Role 2 means storage belonging to an account that is absent in the final
world state. Only the [account terminal](Concrete-trie-account-value.md) may
introduce this storage work, after authenticating final account absence and
the initial account's storage root. Root admission must never directly emit
role 2 work. An intermediate
destruction/deletion event is not a substitute for final authenticated absence.

This module provides consumers of an already-authorized role 2 trie work (channel flag 81)
capability. The account-terminal module implements its producer; this storage
consumer does not itself establish final account absence. Accepting an
untrusted role 2 root input would bypass the final-storage-map obligation for
an account that might still exist, and is
therefore outside the complete program's permitted admission contract.

The conditional guarantee is precise: given that owned capability, initial
storage and the execution endpoints are authenticated as described below.
No result here is an account-deletion authorization or complete root-authentication
claim. The account terminal and root-admission rules must enforce
this boundary in the enclosing program.

## Definition 2. Both cursors describe the initial map

The incoming message is
(81, 20-word work context, eight-word old cursor, eight-word new cursor), with role 2, depth 64,
keyCount 1 and both selected-key suffixes zero. Prefix is the complete secure
key. Owner, generation, raw slot and their
[resource encoding](Concrete-trie-storage-value.md#definition-1-storage-resource-key-and-history)
match the actual execution storage.

Both cursor fields describe the SAME INITIAL storage map, not an initial and
a proposed final map. Their terminal forms are exactly:

- Both empty: (0,0,0,0,zero 4).
- Both the same exhausted initial leaf: (5,viewId,0,0,zero 4).

The present case binds both handles to one view ID directly in the receive
message. Distinct leaf handles, mixed empty/leaf forms, opaque/branch/extension
kinds or nonzero remaining paths cannot match this terminal. The enclosing
role 2 traversal starts with the initial storage reference on both sides and
retains its authenticated initial-map identity.

Each body calls the actual `trie_hash_slot(rawSlot4)` component. Its result
receipt must equal the full trie work (channel flag 81) prefix. This is the existing fixed
Keccak(BE₃₂(slot)) implementation using one distinguished native Keccak-f
visit; a host predicate cannot substitute for that call.

## Definition 3. Initial leaf materialization

`trie_storage_discard_leaf` materializes the single initial view exactly once.
It uses the same twenty-word leaf block and helpers as
[committed storage](Concrete-trie-storage-value.md#definition-3-cached-request-and-ready-response):
viewId, ticket, size, originalClock, sourceKind, originalPathLength,
four-limb original path, valueOffset, valueLength, four-limb claim and decodedStorage 4.

It sends cached-leaf request (channel flag 86), receives the matching decoded-leaf readiness (channel flag 80) with clock+1,
receives the typed read-only decoded-value history (channel flag 79) storage record at timestamp zero and sends the
same record at timestamp one. The actual decoder authenticates the full
original metadata through parser-declared leaf-view metadata (channel flag 85). Neither the terminal
nor the cached decoder fabricates node summary (channel flag 76).

Work role 2 and leaf role 0 have DIFFERENT meanings. Work role 2 selects the
conditional discard policy of
[Definition 1](#definition-1-role-2-authorization-boundary). Leaf decoded-leaf readiness (channel flag 80)/decoded-value history (channel flag 79)
role 0 identifies the decoded data type as a storage scalar. It remains zero
here, exactly as in the existing storage decoder; it is not changed to two.
The decoder supplies the actual nonzero old scalar. No repeated 256-bit
nonzero check is added.

The empty body authenticates old value zero without a leaf request or cache
read. Both cases consume terminal trie work (channel flag 81) without emitting new work.

## Definition 4. Actual execution endpoints

Let oldValue be zero for the empty initial map or the actual decoded initial
leaf scalar. Let finalCurrentValue be an arbitrary 256-bit input value.
Both bodies send the existing raw KV records:

- Current namespace 11 at timestamp zero with oldValue.
- Immutable-original namespace 15 at timestamp zero with oldValue.

They receive:

- Namespace 11 at finalCurrentTS with finalCurrentValue.
- Namespace 15 at finalOriginalTS with oldValue.

These are exactly the
[fifteen-word execution records](Concrete-trie-storage-value.md#definition-1-storage-resource-key-and-history),
using the same owner, generation and raw slot at all four endpoints. There is
no substitute authenticator namespace. Original storage remains authenticated
and unchanged even though final current storage is discarded from persistence.

The independent final timestamps come from the actual complete execution
histories, including zero for unused rows. Their monotone accesses and actual
final records must close in the execution proof. The arbitrary final value is
still bound to that exact namespace 11 endpoint; it cannot differ from what
the execution history produced. What is omitted is a final storage TRIE root,
under the final-account-absence condition. Nothing here makes execution
resource writes unconstrained or changes the immutable-original value.

## Definition 5. Comparison with role 0 committed storage

For ordinary role 0 work, the
[committed-storage terminal](Concrete-trie-storage-value.md#definition-6-binding-actual-kv-endpoints)
requires current namespace 11 to close to the authenticated NEW map value.
If its old/new cursors both use the unchanged initial map, that value is
oldValue. A different final execution value is rejected.

Role 2 work instead deliberately uses the initial map on both sides and
permits any matching final-current endpoint. Only the
[account-removal authorization](#definition-1-role-2-authorization-boundary)
makes that omission legitimate. A role 0 trie work (channel flag 81) cannot be consumed by either
of these role 2 bodies, regardless of its other fields or private metadata.
No terminal can silently upgrade ordinary committed work into discard work.

## Definition 6. Physical interface and factory

Both bodies start with the common nineteen inputs:

| Indices | Data |
|---|---|
| 0 | run |
| 1…3 | three-limb owner |
| 4 | generation |
| 5…8 | rawSlot 4 |
| 9…12 | expected secure four-limb prefix, bound by the actual slot-hash receipt |
| 13 | finalCurrentTS |
| 14 | finalOriginalTS |
| 15…18 | arbitrary finalCurrentValue 4 |

`trie_storage_discard_empty` has these nineteen inputs only.
`trie_storage_discard_leaf` adds the twenty-word block from
[Definition 3](#definition-3-initial-leaf-materialization), starting at index 19,
for 39 inputs total. Its decoded old-value limbs are inputs 35…38; they are
distinct from the final-current limbs at 15…18.

The owner top limb uses a computed canonical 32-bit word in trie work (channel flag 81) and KV
ports. All fixed work constants and empty/leaf cursor fields are bound by
actual receive matching. The original leaf metadata is copied through its
existing request/ready protocol, and the only nontrivial local arithmetic is
originalClock+1. The decoder already checks overflow.

`trieStorageDiscardWorkers` returns exactly the two named bodies. It reuses
`trieStorageLeafPacket`, `trieStorageLeafHistory` and
`trieStorageTerminalCursor` from the published storage-value module.
The maximum local resource tuple remains 37 words; the existing native hash
receipt keeps the global bound at 52. There are no extra flags, root-admission
components, cache declarations or proof-oracle interfaces.

## Definition 7. Conditional refinement statement

Assume an owned role 2 capability issued only by the final-account-absence
path, authenticated initial-map cursor provenance, genuine cached decoding,
an actual secure-slot hash receipt and complete KV history closure. Then the
namespace 11/15 initial values equal the initial map's value at the raw slot,
namespace 15 remains that original value, and namespace 11 closes to the
execution's supplied final value. No proposed final storage map is required
because its owner is absent from the final world state.

The implementation supplies finite matrices and matched packets. This
refinement proof is deferred, as are the account-removal producer, its absence
proof, root-admission exclusion of role 2 and complete root authentication.
The consumer itself does not establish those hypotheses.

## Measured costs and execution evidence

| Component | Inputs | Boolean rows | Terms | Witness words |
|---|---:|---:|---:|---:|
| `trie_storage_discard_empty` | 19 | 0 | 0 | 19 |
| `trie_storage_discard_leaf` | 39 | 62 | 186 | 40 |

Both call `trie_hash_slot` once. The leaf body uses one actual cached decoder
and one read-only decoded-value history (channel flag 79) read. Values and metadata are direct matched words; there
is no final-value comparison, duplicate materialization or Boolean Keccak
permutation. These local costs exclude the existing parser/codec services and
native secure-key callee.

Four actual conditional pipelines cover an empty initial map with a nonzero
final value, hashed initial leaves with zero/full-width changed final values,
and a literal initial leaf with a changed final value. They execute genuine
shared opening, node parsing, fixed-count jump, cached decoding and native
secure-key hashing. Original node summary (channel flag 76), leaf-view metadata (channel flag 85), read-only decoded-value history (channel flag 79), raw declarations and
allocator intermediates close. The only storage boundary is the actual
namespace 11/15 execution initial/final records.

These pipelines start at an explicitly ASSUMED AUTHORIZED role 2 work boundary;
they do not demonstrate a root-admission or account-deletion authorization.
All four close with 49 actual component visits and zero residuals. For the
same four initial maps, genuine role 0 work and role 0 consumers reject the
changed final current values solely at namespace 11.

Eleven additional malformed cases reject wrong initial decoded values,
raw keys, prefixes, coordinated metadata guesses, original/current endpoints,
resource namespace, mismatched initial-map work and wrong work role. False
old values leave read-only decoded-value history (channel flag 79) residuals; coordinated decoder/terminal metadata
guesses leave only 85 residuals. Wrong keys leave actual native-hash call
receipt mismatches, and wrong role/map/path leaves trie work (channel flag 81) unmatched.
Together with the four role 0 comparisons, there are fifteen negative cases.

Artifacts are `/tmp/evm-trie-storage-discard-workers.json`,
`/tmp/evm-trie-storage-discard-costs.csv`,
`/tmp/evm-trie-storage-discard-linked.json`,
`/tmp/evm-trie-storage-discard-report.json` and
`/tmp/evm-trie-storage-discard-frames.json`. The temporary runner is
`/tmp/check-trie-storage-discard.py`. The linked execution reuses the verified
[published storage-value helpers](https://github.com/morgana-gpt/zoltraak/blob/8c805ba15dbd8eae8cfb0684943ae2c9c611779e/ZoltraakEVM/ZkEvm/Circuit/TrieStorageValue.lean#L34-L51)
from commit `8c805ba15dbd8eae8cfb0684943ae2c9c611779e`; this module edits no shared source.
No source tests, example theorems or baseline proofs are added.
