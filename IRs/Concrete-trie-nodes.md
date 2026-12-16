# Concrete trie node parsing

These components bind one encoded RLP node to a digest or literal claim, then
parse its local shape and bounded references to its data. They belong to the
[concrete PermCS library](Concrete.md#constraint-system-level): finite local
matrices, explicit permutation tuples and generated witness kernels.
Keccak-f remains a distinguished relation. Account/storage authentication,
path-depth checks and extension-child topology belong to the planned
[paired traversal](Concrete-trie.md#definition-4-work-cases-and-calls).

## Definition 1. Source view

A **source view** has a globally fresh view ID, an encoded size, a source kind
and four claim limbs. Its bytes start at relative offset zero.

* Kind 0 is an immutable namespace 20 buffer. Its view ID is its buffer owner;
  claim limbs are the low-first EVM digest authenticated by
  [node hashing](Concrete-node-hash.md#definition-2-request-allocation-and-response).
* Kind 1 contains at most 31 literal bytes. Claim limbs store those bytes
  little-endian. The [inline opener](Concrete-inline-nodes.md) allocates the
  view ID and converts the incoming EVM reference by static wiring.

Both kinds enter parsing through the fifteen-word header result:

`[73, run, ticket, viewId, 0, size, clock, headerSize, payloadSize, isList, sourceKind, claim[4]]`.

The request's complete claim is carried through parsing. A ticket can be reused;
it is not a substitute for the hash or literal claim. Fresh view IDs identify
cache keys even when the same bytes are opened more than once.

## Definition 2. Parsed node summary

A **parsed node summary** has nineteen words:

`[76, run, ticket, viewId, size, nextClock, sourceKind, nodeKind, pathLength, path[4], valueOffset, valueLength, claim[4]]`.

The source fields and claim retain the meaning in
[Definition 1](#definition-1-source-view). `path4` is a left-aligned nibble path
in low-first EVM limbs. Its unused trailing nibbles are zero.
The following local shapes are implemented:

| Kind | Shape | Cached references | Value view |
|---|---|---|---|
|0| Empty trie byte `0x80` | None | Zero offset/length |
|1| Sixteen child fields and an empty seventeenth field; at least two nonempty children | Indices 0…15 | Zero offset/length |
|2| Canonical compact path with extension flag and length 1…63, followed by one nonempty child reference | Index 0 | Zero offset/length |
|3| Canonical compact path with leaf flag and length 0…64, followed by one nonempty canonical RLP string | None | Its payload's relative offset and length |

Branch paths are zero. Every shape consumes its exact outer extent.
The [branch parser](Concrete-trie-branch.md) checks each child reference's
outer form. Child-node contents are checked when opened by traversal.
An extension's cached child must still be established to be a branch, and
path length must still agree with the traversal's remaining secure path.

A leaf value has 1…110 payload bytes. Its outer string can be a raw byte,
a short string, or a one-byte long-string length 56…110. The value is a byte
view; [account decoding](Concrete-trie-account.md), storage scalar decoding
and resource binding are subsequent operations. Literal nodes only need raw
and short value forms because the whole node has fewer than 32 bytes.

## Definition 3. Compact-path stage

`trie_path_compact_buffer_h_single/short`, for h=1 or 2, consumes the
[header result](#definition-1-source-view). A path node has at most 148 bytes,
so it cannot need a three-byte outer list header. The first field starts at
fixed offset h; its byte wiring uses word 0 and, when necessary, word 1.

`trie_path_compact_inline_single/short` uses the literal claim directly.
Single-byte HP strings are raw RLP bytes. Other HP strings have 2…33 bytes
and a canonical short-string prefix. Each stage calls the shared
`trie_compact_path_decode` matrix and binds its six result words through the
actual pure receipt. Result-hint carriers are private resource-component inputs.

The stage emits the eighteen-word path cursor:

`[77, run, ticket, viewId, size, clock, position, sourceKind, path[4], pathLength, leafFlag, claim[4]]`.

`position` is the start of the second field and must be strictly below size.
Active buffer reads preserve their words and advance timestamps. An unused
word 1 sends and receives identical records. Literal stages have no memory
ports. Every stage advances its clock once without overflow.

Physical compact-stage inputs are run, ticket, view ID, size, clock and
four-limb claim; buffer forms then take word 0LE 4, word 1LE 4 and their two timestamps;
all forms end with six HP result hints. There are 25 buffer inputs or 15
literal inputs.

## Definition 4. Extension and leaf stages

The remaining stages receive the [path cursor](#definition-3-compact-path-stage)
with a fixed source kind and leaf flag. Their common physical inputs are
run, ticket, view ID, size, clock, position, four-limb path, path length and four-limb claim:
fifteen scalar words.

The thirty-two `trie_extension_buffer_a` bodies use fixed byte alignment a.
The literal body uses a bounded variable window. Each calls
`trie_child_reference_decode`, requires a nonempty reference consuming
exactly the remaining bytes, and declares index 0 in the
[reference cache](#definition-5-reference-history). Buffer forms append two
LE words, two old timestamps, seven result hints and a cache closing stamp:
33 physical inputs. Literal form appends only the hints and closing stamp:
23 inputs. A second buffer word is active only when the encoded field crosses
the first word boundary.

The three `trie_leaf_value_buffer_single/short/long` bodies check the outer
value prefix, minimal encoding and exact node end. A second word is needed
only when a multi-byte header starts at byte 31. They append two LE words
and two timestamps, then a leaf-view closing stamp, for 26 inputs. The two
literal value bodies add only that closing stamp, for sixteen inputs.
Their summary records the actual payload offset
and length; the bytes stay in the source view.

`trie_node_empty` consumes an empty-trie header and emits an empty summary.
Its eight inputs are run, ticket, view ID, clock and four-limb digest. It performs no
further read.

## Definition 5. Reference history

A **reference history** has key(viewId,fieldIndex) and record:

`[78, viewId, fieldIndex, timestamp, referenceKind, inlineSize, payload[4]]`.

Its value is the complete decoded reference, with the kinds and payload
representation of the
[child-reference decoder](Concrete-trie.md#definition-6-child-reference-outer-decoder).
Metadata and payload share one timestamp. Cache readers must preserve that
whole value and strictly advance its timestamp.

Each field parser declares its history inline: it sends the initial record
at timestamp 0 and receives its promised final record with the same value.
Fresh view IDs and the strictly increasing branch-field index prevent key
reuse. Extension and branch parsing consume the same linear header result,
so their cache indices cannot overlap for one view. There is no additional
cache declaration visit.

The witness knows the later cache history when choosing each closing stamp.
Zero closes an unobserved cache entry. A nonzero closing stamp is an explicit
obligation for later traversal clients. Every cache fact used by traversal
must be connected to its initial/final records; an unconstrained kind bit or
self-cancelling claim is insufficient.

Leaf-value stages also declare one immutable metadata history:

`[85, viewId, timestamp, run, ticket, size, clock, sourceKind, pathLength, path[4], valueOffset, valueLength, claim[4]]`.

Its clock is the produced parsed-summary clock. This retains the genuine
parser metadata while traversal follows a leaf path. A later value decoder
can read that metadata without forcing absent-key proofs to decode the value.
The parser sends timestamp 0 and receives the promised final record with the
same metadata. Original node summary (channel flag 76) remains a distinct fact; cached decoding
must use a separate request tag so cached facts cannot manufacture parser
facts. Stamp 0 closes unused metadata; a later reader supplies its final stamp.

## Definition 6. Executable coordinator

`src/programs/evm/trie_nodes.rs` provides `NodeParseJob`, `execute_open`,
`execute` and JSON wrappers. The component tool accepts `trie-node-open` or
`trie-node` followed by a job file. Source is either
`{kind:"hash",bytes:[...],expected_digest:[four EVM limbs]}` or
`{kind:"inline",bytes:[...]}`. Other job fields are run, ticket, next_owner
and optional cache_final_timestamp (default 0), cache_final_timestamps
(per-field overrides), and leaf_view_final_timestamp (default 0).

Host byte inspection chooses a witness route. Actual header, HP, reference
and value matrices check that route. Pure advice is obtained by executing the
real codec once; `Program.run_with` checks target, arguments and result arity,
then reuses that execution's frames in the wrapper. The coordinator validates
local/native equations and complete padded permutation balance.

Open reports expose the request, summary, allocator endpoints, current raw
memory, its outstanding declaration demand, and both cache endpoints.
The incoming boundary includes initial raw words and the promised final cache
records; the outgoing boundary contains current raw words, declaration demand
and initial cache records. A cache client composes in the opposite direction:
it consumes initial records and supplies the promised final records.

Per-field overrides let shared-subtree traversal read selected references
while closing unobserved fields at zero. The separate leaf-view promise
controls metadata use. Standalone execution requires all closing stamps zero and closes raw
words with the actual declaration components after parsing. Further readers use
the open API so declarations can close at their later final timestamps.

Generate the focused library without loading unrelated opcode factories:

```sh
cd ZoltraakEVM
lake build ZkEvm.Circuit.TrieNodes
lake env lean --run ExportTrieNodes.lean /tmp/trie-nodes.json
cd ..
cargo run --locked --manifest-path tools/evm-components/Cargo.toml -- \
  /tmp/trie-nodes.json trie-node /tmp/node-job.json
```

For example, the following job parses a local inline leaf at a terminal path:

```json
{"run":1,"ticket":1,"next_owner":1,"source":{"kind":"inline","bytes":[194,32,1]}}
```

This is an executable syntax boundary. The enclosing traversal authenticates
the request and supplies its path context.

## Definition 7. Costs and refinement targets

The path factory has 45 matrices, totaling 17,091 Boolean rows and 93,096 terms.
This counts each physical body once and excludes visits to shared codecs.

| Body | IDs | Rows per visit |
|---|---:|---:|
| Empty summary |1|0|
| Buffer compact path |4|161…334 plus 827 for the HP codec|
| Literal compact path |2|96/132 plus 827 for the HP codec|
| Buffer extension reference |32|344…356 plus 737 for the reference codec|
| Literal extension reference |1|1,411 plus 737 for the reference codec|
| Buffer leaf value |3|422/877/852|
| Literal leaf value |2|353/678|

The focused factory has 105 Lean bodies, including hashing, headers, branches
and the two shared codecs. Rust appends its 23 existing kernels, making 128
components. The largest tuple remains 52 words from a Keccak receipt.
Literal reference-window selection remains an efficiency-review item.

Actual combined executions cover all HP lengths 0…64 for leaves, extension
lengths 1…63, every buffer-extension alignment, raw/short/long value prefixes,
literal branches/extensions/leaves, and a 532-byte branch. Independent RLP
encoding supplies the expected paths, byte spans and cached references.
There are 220 closed syntax executions and 2 explicit open-boundary executions:
2,073 actual component visits including 148 distinguished Keccak-f visits.
Fourteen malformed encodings reject in actual matrix equations. Changed
summary, cache payload and open memory timestamps reject against the actual
permutation endpoints. Open cache promises remain obligations for future
traversal clients; these runs do not supply those clients.

The focused source export and costs are
`/tmp/evm-trie-nodes-final.json` and `/tmp/evm-trie-nodes-final-costs.csv`.
The temporary execution reports and selected frames are
`/tmp/evm-trie-node-pipeline-report.json` and
`/tmp/evm-trie-node-pipeline-frames.json`. No source test suite or example
theorems were added.

Soundness must show that an accepted complete parser has the local shape in
[Definition 2](#definition-2-parsed-node-summary), with every returned path,
value span and cached reference derived from the claimed bytes. Buffer
claims use actual Keccak binding; literal claims use their supplied bytes.
Completeness must construct such a finite trace for each admitted local
shape with sufficient fresh IDs and clocks. Strict field progress, exact
extent and increasing active timestamps rule out detached parser cycles.
These are refinement targets; circuit/export/compiler proofs remain deferred
until implementation and cost review. Full trie canonicality and root
authentication are separate traversal obligations.
