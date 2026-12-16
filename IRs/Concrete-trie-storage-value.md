# Terminal committed-storage binding

These five components bind a terminal paired-trie storage value to the actual
current and immutable-original KV histories used by storage opcodes. They
consume terminal trie work (channel flag 81), request genuine cached leaf decoding when needed,
read the decoded value history and call the native-backed secure-slot hash.
They do not introduce a storage authenticator, KV service or alternate state
namespace. This is a local terminal stage; it does not complete root or EVM
state-transition authentication.

## Definition 1. Storage resource key and history

A storage resource key is an owner address, generation and raw 256-bit slot.
The owner has three low-first limbs with a canonical 32-bit top limb; the slot
has four low-first EVM limbs. Generation has a full 64-bit carrier.

The existing fifteen-word KV record is
(1, space, owner₀, owner₁, owner₂, generation, slot₀, slot₁, slot₂, slot₃,
timestamp, value₀, value₁, value₂, value₃).
Space 11 is current persistent storage. Space 15 is immutable transaction-original
storage. These are the direct
[`kvPort` records](https://github.com/morgana-gpt/zoltraak/blob/174bd4c865dc59ba372452499c2ae2092eec8610/ZoltraakEVM/ZkEvm/Circuit/Journal.lean#L15-L17)
used by SLOAD/SSTORE, including
the immutable-original read used by SSTORE pricing. The trie key does not
replace the raw slot in these records.

The secure trie key is Keccak(BE₃₂(slot)), where BE₃₂ includes all thirty-two
big-endian bytes, including leading zeros. Each terminal body calls the actual
named `trie_hash_slot` component with the four raw slot limbs. Its result
receipt is bound to the exact prefix used by terminal work. The callee invokes
the distinguished Keccak-f component; the terminal does not accept a host
predicate asserting that a slot hashes to a supplied key.

## Definition 2. Terminal paired work

The terminal consumes one
[37-word work message](Concrete-trie-work.md#definition-3-work-message).
Its context binds role 0, depth 64, keyCount 1 and both selected-key suffixes
to zero. The right-aligned prefix is the full secure key of
[Definition 1](#definition-1-storage-resource-key-and-history). Run, owner and
generation identify the applicable storage resource boundary.

Each old/new cursor is exactly one of:

- Empty: (0, 0, 0, 0, zero 4).
- Exhausted leaf: (5, viewId, 0, 0, zero 4).

Opaque, branch and extension cursors cannot match this terminal receive.
The incoming work's authenticated-view and path provenance are obligations
of the enclosing traversal. Actual opening and
[jumps](Concrete-trie-jump.md#definition-5-outgoing-work-and-progress) supply
exhausted leaf cursors while preserving their view handles.
An empty side authenticates value zero; a present leaf authenticates its
nonzero decoded storage scalar.

## Definition 3. Cached request and ready response

A present view is materialized through the existing
[cached-leaf request (channel flag 86)](Concrete-trie-leaves.md#definition-1b-cached-leaf-request-channel-flag-86):
(86, run, ticket, viewId, size, originalClock, sourceKind, 3,
originalPathLength, four-limb original path, valueOffset, valueLength, four-limb claim, 0).

The terminal receives the matching
[decoded-leaf readiness (channel flag 80)](Concrete-trie-leaves.md#definition-3-decoded-leaf-readiness-channel-flag-80), replacing channel flag 86 by
80 and originalClock by originalClock+1. Every other field is identical.
The original path metadata is retained: an exhausted traversal cursor's zero
remaining path does not imply that the original parsed HP path was zero.
The viewId is the handle in the actual terminal trie work (channel flag 81) cursor.

These full original-summary fields are private guesses until the actual leaf
decoder matches its readonly
[leaf-view metadata (channel flag 85)](Concrete-trie-leaves.md#definition-1a-deferred-leaf-view-channel-flag-85).
Only the real parser declares that original metadata. The cached decoder
reads it from timestamp 0 to 1 and emits distinct decoded-leaf readiness (channel flag 80). The terminal
neither consumes nor emits node summary (channel flag 76), and no decoder recreates a parser fact.
The enclosing opener consumes the actual original node summary (channel flag 76) independently.

Source kind and all claim words are copied intact. The same terminal body can
use a hashed namespace 20 buffer or literal LE claim bytes, because the actual
cached decoder supplies the appropriate byte semantics. The terminal only
computes originalClock+1; the actual decoder already rejects clock overflow.
A wrapping clock guess cannot be fulfilled by a valid cached decode.

## Definition 4. Decoded readonly value

The storage form of
[decoded-value history (channel flag 79)](Concrete-trie-leaves.md#definition-4-decoded-value-history-channel-flag-79) is
(79, viewId, timestamp, 0, 0, storageValue 4, zero 4, zero 4).
The role is zero, the nonce is zero and the final root/hash fields are zero.
An account history cannot supply this record.

For each materialized view, the terminal receives this record at timestamp
zero and sends identical typed data at timestamp one. The real cached decoder
sends its initial record at zero and must promise its final record at one,
so the complete histories close. This is an actual constant 0→1 read, not an
arbitrary guessed decoded value or an extra read-service component.

The storage decoder enforces canonical RLP and excludes zero for a present
leaf. The terminal reuses that fact through the matched history; it adds no
repeated 256-bit nonzero circuit. Incorrect private value hints, including
zero, leave unmatched decoded-value history (channel flag 79) records.

## Definition 5. Five presence cases

| Component suffix | Authenticated old value | Authenticated new value | Materializations |
|---|---|---|---:|
| `empty_empty` | 0 | 0 | 0 |
| `empty_leaf` | 0 | New leaf's value | 1 |
| `leaf_empty` | Old leaf's value | 0 | 1 |
| `distinct_leaf_leaf` | Old leaf's value | New leaf's value | 2 |
| `shared_leaf_leaf` | One shared value | That same shared value | 1 |

Names are prefixed by `trie_storage_value_`. The distinct case checks that
old and new view IDs differ using one 64-bit inequality. Each view has its
own original metadata, request, decoded-leaf readiness (channel flag 80) and decoded history read. The shared
case binds both trie work (channel flag 81) leaf handles to the same view by their receive fields
and uses one request and history read. It does not decode the same immutable
view twice or compare two independently guessed 256-bit values.

These are role 0 committed-storage cases. Role 2 discarded-account storage,
where the persisted root can remain old while current execution storage is
arbitrary, is deferred to its own lifecycle-aware integration.

## Definition 6. Binding actual KV endpoints

For the old/new values of
[Definition 5](#definition-5-five-presence-cases), the terminal sends:

- Current space 11 at timestamp zero with oldValue.
- Original space 15 at timestamp zero with oldValue.

It receives:

- Current space 11 at finalCurrentTS with newValue.
- Original space 15 at finalOriginalTS with oldValue.

All four records use the same owner, generation and raw slot of
[Definition 1](#definition-1-storage-resource-key-and-history). These are the
actual execution-resource initial declarations and final endpoints. Immutable
original storage remains equal to the authenticated old value while current
storage closes to the authenticated new value.

The two final timestamps are independent full 64-bit inputs. Complete
execution histories supply their actual last timestamps and monotone access
chains. Timestamp zero is valid for an unused history; identical zero-time
initial/final records can cancel. This terminal does not impose a false
synchronization between current reads and original-value reads.
No fabricated writer or separate authentication namespace bridges the endpoints.
The enclosing execution proof must close these real histories.

## Definition 7. Physical input interface

The common fifteen inputs are:

| Indices | Data |
|---|---|
| 0 | run |
| 1…3 | three-limb owner |
| 4 | generation |
| 5…8 | raw slot 4 |
| 9…12 | expected secure four-limb prefix, bound to the actual hash call receipt |
| 13 | finalCurrentTS |
| 14 | finalOriginalTS |

Each present leaf adds a twenty-word block:
(viewId, ticket, size, originalClock, sourceKind, originalPathLength,
four-limb original path, valueOffset, valueLength, four-limb claim, decodedStorage 4).
The first block starts at input 15. Only the distinct case has a second block,
starting at input 35. The shared case uses its single block for both cursors.

Thus empty/empty has 15 inputs, one-present/shared cases have 35 and distinct
leaf/leaf has 55. These private input counts do not enlarge resource tuples.
The owner top limb is bound through a computed canonical 32-bit word in both
trie work (channel flag 81) and KV ports; irrelevant private upper bits are not individually pinned.
All other leaf metadata is copied through its actual request/ready pair,
where the existing decoder and leaf-view metadata (channel flag 85) supply the canonical fields.

`trieStorageValueWorkers` returns exactly the five bodies in
[Definition 5](#definition-5-five-presence-cases). Each consumes terminal work
without emitting further trie work (channel flag 81). The largest local resource tuple is 37 words;
decoded-leaf readiness (channel flag 80)/cached-leaf request (channel flag 86) use 20, decoded-value history (channel flag 79) uses 17 and the actual KV records use 15.
The native hash's existing Keccak-f receipt remains within the global
52-word bound.

## Definition 8. Refinement and ownership obligations

The intended later refinement states: given owned
[terminal work](#definition-2-terminal-paired-work), genuine cached-decoder
protocol completion and the actual secure-slot hash receipt, the declared
space 11/15 initial values are exactly the authenticated old storage value,
the space 11 final value is exactly the authenticated new value, and the
space 15 final value remains the original old value. Empty sides contribute
zero, and present sides contribute actual nonzero decoded scalars.

This requires the traversal's selected-key uniqueness and view/path provenance,
fresh view IDs, read-only decoded-value history (channel flag 79)/85 ownership, correct native-call component IDs and
actual execution-history closure. The matrices and message contracts are
implemented; these mathematical refinement proofs remain deferred. Account
root admission, unselected-frontier preservation, role 2 lifecycle handling
and complete state-transition authentication remain separate obligations.

## Measured costs and complete local boundary executions

| Case | Inputs | Boolean rows | Terms | Witness words |
|---|---:|---:|---:|---:|
| Empty/empty | 15 | 0 | 0 | 15 |
| Empty/leaf | 35 | 62 | 186 | 36 |
| Leaf/empty | 35 | 62 | 186 | 36 |
| Distinct leaf/leaf | 55 | 188 | 690 | 58 |
| Shared leaf/leaf | 35 | 62 | 186 | 36 |

The family totals 374 Boolean rows and 1,248 terms. Each original-clock
increment costs 62 rows/186 terms, and the distinct-UID guard costs 64/318.
Values and original metadata are direct matched words. These local costs
exclude the existing parser/leaf codecs and the secure-key callee. Each body
calls `trie_hash_slot` exactly once, regardless of presence or sharing; that
callee uses one distinguished native Keccak-f visit, not a Boolean permutation.

Eight temporary executions cover all five cases, hash/literal views,
zero/one/mixed/top-bit raw slots, scalar 127/128 transitions and a full-width
new value. They start from actual opaque/empty trie work (channel flag 81), execute genuine
published side/shared opening, actual node hashing/parsing, a jump to depth 64,
cached decoding and the terminal's native key hash. Original node summary (channel flag 76), leaf-view metadata (channel flag 85),
decoded-value history (channel flag 79), raw-memory declarations and allocator intermediates all close.
The only storage boundary is the intended actual namespace 11/15 execution
initial/final endpoints. No host authentication predicate or synthetic KV
writer is used.

All eight pipelines close with 125 actual component visits and zero residuals.
There are nine actual leaf materializations: shared UID cases use one each,
distinct cases two. Eight secure-slot hash calls and five hashed-node
verifications account for thirteen native Keccak-f visits. The temporary
[side-opening dependency](https://github.com/morgana-gpt/zoltraak/blob/cd6526c552a728f6722c97bec8a5ffa40d3c7ee6/ZoltraakEVM/ZkEvm/Circuit/TrieSideOpen.lean#L16-L63)
is published commit `cd6526c552a728f6722c97bec8a5ffa40d3c7ee6`. It is used only
in the execution artifact; this module depends only on its published source base.

Eleven negative cases distinguish failure mechanisms. Actual present-zero
leaf bytes and equal-UID use of the distinct body fail matrix checks. A wrong
HP path leaves unmatched trie work (channel flag 81), a wrong raw slot leaves unmatched actual
hash-call receipts, and a false decoded-value hint leaves only 79 residuals.
Coordinated false metadata in both the actual decoder and terminal closes
86/80 but leaves only original 85 residuals, proving the parser dependency
was not bypassed. Tampered current/original final KV values or timestamps
leave the corresponding actual KV endpoints unmatched. Wrong terminal count
or secure prefix also fails the matched boundary.

Artifacts are `/tmp/evm-trie-storage-value-workers.json`,
`/tmp/evm-trie-storage-value-costs.csv`,
`/tmp/evm-trie-storage-value-linked.json`,
`/tmp/evm-trie-storage-value-report.json` and
`/tmp/evm-trie-storage-value-frames.json`. The temporary runner is
`/tmp/check-trie-storage-value.py`. No source tests, example theorems or
baseline proofs are added.
