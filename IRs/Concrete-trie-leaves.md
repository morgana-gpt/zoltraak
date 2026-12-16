# Byte-backed trie leaf decoding

These finite resource matrices consume a [parsed leaf](Concrete-trie-nodes.md#definition-2-parsed-node-summary)
or its authenticated deferred request, read its authenticated value bytes, invoke an actual unsigned/account decoder,
and declare one typed readonly decoded-value history. This is local trie
syntax and byte decoding. Binding those values to execution KV histories,
secure-path traversal and complete state-root authentication remains outside
this layer.

## Definition 1. Parsed value and role

The input is the full nineteen-word parsed summary, with nodeKind fixed 3:

`[76, run, ticket, viewId, size, clock, sourceKind, 3, pathLength, path[4], valueOffset, valueLength, claim[4]]`.

`valueOffset` and `valueLength` select the payload of the leaf's second outer
RLP string, relative to the encoded node. The entire source claim, path and
extent remain matched fields. SourceKind 0 means namespace 20 bytes bound to
an EVM digest; sourceKind 1 means literal little-endian claim bytes.

Role 0 is storage. Its selected bytes are the canonical RLP encoding of a
nonzero 256-bit unsigned scalar, of length 1…33. For example, value 128 has
inner bytes 8180, while the leaf's outer value field is 828180. The outer
string parser removes only the latter wrapper. Inner 80 denotes zero and
is rejected: absent storage slots represent zero.

Role 1 is an account. Its selected bytes are the canonical account RLP list
of nonce, balance, storage root and code hash, of length 70…110. Nonce fits 64
bits; the other fields have their [account-codec](Concrete-trie-account.md)
representations. No account can fit a literal node of at most 31 bytes, so
there is no literal account body.

### Definition 1a. Deferred leaf view (channel flag 85)

The five actual leaf-value parser bodies also declare one readonly metadata
record inline, without a declaration-service visit:

`[85, viewId, timestamp, run, ticket, size, clock, sourceKind, pathLength, path[4], valueOffset, valueLength, claim[4]]`.

This nineteen-word record stores the produced leaf summary's attributes;
clock is that summary's clock. The parser sends it at 0 and receives the same
metadata at one promised final timestamp. It does not decode the inner
account or storage value. An absent-key path can use node summary (channel flag 76) and close 85
at 0 without invoking any heavy account decoder.

### Definition 1b. Cached-leaf request (channel flag 86)

An enclosing client requests a present leaf's value using a full twenty-word
request, containing all summary attributes and a canonical role 0 or 1:

`[86, run, ticket, viewId, size, clock, sourceKind, 3, pathLength, path[4], valueOffset, valueLength, claim[4], role]`.

These metadata words are witness guesses until the decoder matches the
actual [leaf-view metadata (channel flag 85)](#definition-1a-deferred-leaf-view-channel-flag-85). The same input fields
supply both the request and metadata tuples; there are no data muxes.
The decoder receives 85 at 0 and sends identical metadata at 1 on the cached
route, reserving a single materialization of that initial view token.
On the direct route its 85 input/output both have timestamp 0 and cancel.
The stored clock is the original summary clock, before decoded-leaf readiness (channel flag 80) advances it.

No separate materializer, hash, memory copy, allocator or decoder family is
introduced. Only the actual parser emits 76. A cached request cannot
bootstrap a parser fact from metadata: the decoder emits 80 and never 76.
The enclosing work opener consumes the original node summary (channel flag 76) independently of the
requested value decoding, and chooses the view's decoding route.

## Definition 2. Physical inputs

Every body begins with the eighteen payload words of
[node summary (channel flag 76)](#definition-1-parsed-value-and-role):

| Inputs | Meaning |
|---|---|
|0,1,2| run, ticket, viewId |
|3,4,5,6,7| encoded size, clock, source kind, node kind, path length |
|8…11| four-limb path |
|12,13| value offset, value length |
|14…17| full source four-limb claim |

Source/node kinds are fixed in the matched message by the chosen body;
the corresponding private hint slots 5/6 are unused. Size and offset use
canonical ten-bit computed message ports, and length uses a canonical
seven-bit port. Discarded private high bits cannot appear on the wire.

There are 32 `trie_leaf_decode_account_buffer_a` bodies and 32
`trie_leaf_decode_storage_buffer_a` bodies, for byte alignment a=0,…,31.
One `trie_leaf_decode_storage_inline` body handles literal bytes.

| Body | Additional physical inputs | Total scalars |
|---|---|---:|
| Account buffer |18…37: five LE words;38…42: old timestamps;43…55: thirteen decoder-result hints;56: promised final 79 timestamp;57: source selector |58|
| Storage buffer |18…25: two LE words;26…27: old timestamps;28…31: four decoder-result hints;32: promised final 79 timestamp;33: source selector |34|
| Storage literal |18…21: four decoder-result hints;22: promised final 79 timestamp;23: source selector |24|

The final selector is one computed bit. Mode 0 receives original node summary (channel flag 76) with a
trailing zero, equivalent to the original nineteen-word tuple under bus
padding. Mode 1 receives [cached-leaf request (channel flag 86)](#definition-1b-cached-leaf-request-channel-flag-86)
with the body's role appended. The 65 bodies are shared by both routes;
there is no second family of decoders. Flags 76/86 are computed canonical
values, not arbitrary private dispatch labels.

Each source word has four 64-bit limbs, little-endian both within and between
carriers. Result hints are authenticated by the actual pure-call receipt;
they are not trusted decoded values.

## Definition 3. Decoded-leaf readiness (channel flag 80)

A leaf component consumes original node summary (channel flag 76) or cached-leaf request (channel flag 86) and emits the same distinct
twenty-word result:

`[80, run, ticket, viewId, size, clock+1, sourceKind, 3, pathLength, path[4], valueOffset, valueLength, claim[4], role]`.

All fields except flag and clock are preserved, and role is appended.
No leaf component re-emits 76. In particular, a decoder cannot manufacture a
self-cancelling node summary (channel flag 76) input/output pair detached from the real parser.
The clock increments without wrap. Later leaf clients consume 80 when reading
[the decoded history](#definition-4-decoded-value-history-channel-flag-79).

## Definition 4. Decoded-value history (channel flag 79)

Each decoding transition declares one typed history for the globally fresh
viewId:

`[79, viewId, timestamp, role, nonce, balanceOrStorage[4], storageRoot[4], codeHash[4]]`.

This has seventeen words. Account fields are the actual thirteen account
decoder outputs: nonce, four low-first EVM balance limbs, four storage-root
limbs and four code-hash limbs. Storage sets nonce/root/hash to literal zero
and stores its four decoded low-first EVM scalar limbs in balanceOrStorage 4.
The role prevents an account record from serving as a storage record.

The component sends this tuple at timestamp 0 and receives the same typed values
at one privately supplied promised final timestamp. It allocates no new ID.
There is one declaration per decoded node view, with no separate allocator,
read/write service or value copied into RAM.

Without readers, promised final timestamp 0 closes the declaration locally.
With future readers, open execution owes the final 79 record and supplies the
initial 79 record to those clients. Actual clients must preserve the decoded
fields and implement strictly advancing histories before satisfying that
promise. A promised future record alone is not an implemented KV binding.

## Definition 5. Byte reads and actual decoder calls

Buffer alignment is checked against valueOffset mod 32. The account body
constructs a statically wired 112-byte window from at most five namespace 20
words. It calls:

`trie_account_decode(valueLength,14 LE carriers) → 13 fields`.

The codec enforces exact canonical account extent 70…110; unused following
bytes in the window need not be zero. Storage constructs exactly 33 bytes
from at most two words and calls:

`trie_uint256_decode(valueLength,5 LE carriers) → 4 scalar limbs`.

The final storage carrier has only one byte and upper 56 bits zero. Inner
prefix 80 is the unique canonical zero encoding, so the storage component
rejects that byte instead of OR-reducing 256 decoded bits. The actual codec
also rejects nonminimal integers, leading zeroes and inconsistent lengths.

Literal storage selects a bounded window directly from the four LE claim
limbs using a five-bit byte shift. It performs no memory operations. The
encoded extent is at most 31 bytes, so the shift cannot truncate a valid
selected value.

Each body checks the complete value ends exactly at the encoded node size,
length is in its role's bounds, and the source geometry is bounded. An active
raw word is read at a timestamp strictly below the summary clock and
preserved at that clock. Optional inactive slots send and receive identical
tuples, requiring neither declarations nor timestamp advances. The source
keys remain distinct; one raw snapshot per key records its latest timestamp.

## Definition 6. Executable coordinator and boundaries

`src/programs/evm/trie_leaf.rs` exports `LeafDecodeJob`, `LeafDecodeExecution`,
`execute_open`, `execute`, and both JSON variants. A job contains:

`{node: NodeParseJob, role: "storage" or "account", leaf_final_timestamp: 0, from_cached_view: false}`.

The final timestamp defaults 0 and from_cached_view defaultsfalse. The nested node job is the existing
[hash/literal parser job](Concrete-trie-nodes.md#definition-6-executable-coordinator).
The coordinator executes that real parser's open path and requires a leaf
summary with no reference-cache declarations. It executes the actual chosen
pure decoder once, uses its outputs as private advice, then reuses that exact
execution's frames through `Program.run_with`. Target, arguments and result
arity must match the body call. No hash or decoding oracle and no duplicate
helper witness generation is used.

Direct mode requires the child node's leaf_view_final_timestamp0 and appends
selector 0 to the existing decoder inputs. Cached mode sets that child promise
to 1 and passes selector 1 to the same leaf body. Its additional incoming
boundary is full cached-leaf request (channel flag 86); original parsed 76 remains outgoing for the
enclosing work opener. The 85 history closes internally in the leaf body. The coordinator does not silently consume original node summary (channel flag 76) on
the cached route or manufacture a substitute parser fact.

The report contains materialization_request (None for direct, full cached-leaf request (channel flag 86) for cached),
the full parsed_summary19, ready 20, actual initial/final
decoded-value history (channel flag 79), request and allocator endpoints, outstanding raw declaration
demand, initial/current raw snapshots, closure state and physical visits.
`validate(program)` checks all local/native equations, exact decoded-leaf readiness (channel flag 80) summary
preservation, the actual decoded-value history (channel flag 79) ports, and complete padded permutation
balance against the declared endpoints.

Open initial endpoints are request, allocator, initial raw words and promised
final 79. Open final endpoints are decoded-leaf readiness (channel flag 80), advanced allocator, outstanding
node declaration demand, current raw words and initial 79. Literal nodes have
no raw words or declaration demand. Cached mode additionally has incoming full cached-leaf request (channel flag 86)
and outgoing original node summary (channel flag 76); its leaf-view metadata (channel flag 85) history closes inside the decoder. A downstream raw reader or typed leaf
client must continue these actual histories before closure.

Standalone execution requires decoded-value history (channel flag 79) and parsed-reference history (channel flag 78) cache timestamps 0.
Direct mode also requires leaf-view 85's timestamp 0; cached mode selects 1
and fulfills that metadata promise internally. It calls the same
open path, then executes real node declaration batches and anchor using the
latest raw timestamps after leaf decoding. It does not close declarations
at the earlier parser timestamps. Its remaining endpoints are request,
allocator, decoded-leaf readiness (channel flag 80), advanced allocator and the matching initial/final 79
records at 0. Account/storage KV state authentication is still a future client.

## Definition 7. Costs and refinement target

The 65 physical bodies total 29,708 Boolean rows and 159,968 Boolean terms.
These counts instantiate each body once and exclude shared codec visits.

| Family | IDs | Rows | Terms | Witness words |
|---|---:|---:|---:|---:|
| Storage buffer |32|347…358|1756…1816|38|
| Account buffer |32|479…622|2582…3419|64…66|
| Storage literal |1|1421|9226|44|

The source selector adds one witness word and two leaf-view metadata (channel flag 85) ports per body,
with no Boolean-row/term increase and no additional component IDs. The
materialization is folded into the same 65 bodies.

The literal's variable byte alignment is its main cost. Buffer windows use
fixed wiring; geometry uses ten/seven-bit arithmetic, with 64-bit clocks
only where required by the history protocol. Shared unsigned/account
decoders cost 1,649/6,386 rows respectively. The largest tuple remains 52
words in the existing Keccak receipt; decoded-leaf readiness (channel flag 80) has 20, decoded-value history (channel flag 79) has 17 and
the account decoder receipt has 30.

Actual complete executions cover all 32 source alignments for both buffer
roles, every storage payload width 1…32 bytes, raw/tagged integer transitions,
account length 70…110 boundary values, literal storage through value offset 30,
and two explicit open 79 promises. The 113 accepted pipelines contain 1,336
actual component visits and 119 distinguished Keccak-f visits.111 use
standalone closure (literal sources need no raw declarations); two expose
future cache obligations. Nine
malformed/zero cases reject through the actual component equations.

Changed Ready/path/cache fields and open raw timestamps reject against the
actual endpoints. Three additional focused leaf-body executions close their
parsed-summary/raw/decoded-leaf readiness (channel flag 80) boundaries, including account bytes with nonzero
padding outside the encoded extent. These are body-boundary cases, not new
full hash traces. Their six actual visits include real codec receipts.
Wrong private result hints can leave individual local matrices valid, but
produce unmatched actual pure-call receipts and fail the complete permutation
boundary; these are not claimed to be local Boolean-equation failures.
Temporary reports and selected frames are `/tmp/evm-trie-leaf-report.json`,
`/tmp/evm-trie-leaf-frames.json` and `/tmp/evm-trie-leaf-body-report.json`.
The 65-body focused export is `/tmp/evm-trie-leaf-workers.json`; its runnable
parser/decoder-linked counterpart is `/tmp/evm-trie-leaf-linked.json`.

The lazy followup reruns all 113 direct pipelines and nine malformed cases
against the leaf-view metadata (channel flag 85) parser dependency. Six cached hash/literal pipelines
(including account min/max values and two open 79 promises) close with incoming
full cached-leaf request (channel flag 86) and outgoing original node summary (channel flag 76). They take 66 actual component visits, exactly
the same visit counts as direct decoding; no materializer is invoked. Changed
cached metadata produces unmatched 85 records, a wrong role produces unmatched
86 requests, and a wrong source selector produces unmatched 76/85/86 records.
These negative traces have valid local matrices but fail global composition.
A parser-only account-leaf execution has no account-decoder or leaf-decoder
visit; it is the syntax boundary before an enclosing lookup decides whether
the value is needed, not a complete absent-key proof by itself.
Artifacts are `/tmp/evm-trie-leaf-lazy-workers.json`,
`/tmp/evm-trie-leaf-lazy-linked.json`, `/tmp/evm-trie-leaf-lazy-report.json`
and `/tmp/evm-trie-leaf-lazy-frames.json`. Direct compatibility results are
in `/tmp/evm-trie-leaf-lazy-direct-report.json`.

The refinement still to prove states: an accepted leaf transition preserves
its parsed source/path/extent claim, decodes exactly its selected value bytes
according to the role, declares one matching typed immutable 79 history and
emits the corresponding decoded-leaf readiness (channel flag 80) with one clock advance. Completeness must
construct the bounded source visits and actual decoder receipt for every
admitted leaf. Root authentication, secure-path exhaustion, paired traversal,
account/storage KV binding and full cryptographic soundness are separate
obligations. No baseline Boolean-circuit proofs or source tests are added.
