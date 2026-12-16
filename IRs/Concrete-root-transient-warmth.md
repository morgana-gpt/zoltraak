# Root transient storage and access warmth

## Definition 1. Message boundary

This family closes transient storage and access warmth for one
[clean admitted message](Concrete-root-admission.md#definition-1-scope-and-prelude).
StateRootBefore is after the transaction prelude. That prelude supplies a
fresh generation g and the complete initial warm-address set WA and
warm-slot set WS; transient storage is empty. The family does not derive
those sets from a private trace or implement transaction validation/fees.
The admitted execution gas remains below 2³². These declarations change no
gas, execution clock or EVM state value.

WA and WS are authoritative literal PUBLIC/owned admission data, derived
from the same admitted-message context as 89 and 90. A proof whose public
input contains only their commitments needs an actual opening/binding
client as an additional obligation. Witness-generated fact packets do not
constitute an opening. This explicit literal boundary does not replace the
broader goal of public commitment and complete root acceptance.

A component is a matrix with resource ports; a visit is one instance.
There are eight components here. [Input/history declarations](Concrete-root-input-history.md)
add three more. No runtime read/write service is introduced; existing
opcodes and rollback retain their inline resource ports.

## Definition 2. Resource histories

The fifteen-word resource record is

`[1, namespace, owner[3], generation, key[4], timestamp, value[4]]`.

Owners are numeric 160-bit addresses in three low-first 64-bit carriers,
with 32 bits in the third. Keys/values retain all 256 bits in four low-first
carriers. Namespace 12 is transient storage,13 slot warmth and 14 account
warmth. Account warmth has literal key 0, so it cannot alias arbitrary slot
keys. All frames of this message use the admitted generation g.

A transient declaration supplies initial value 0 at timestamp 0 and receives
the actual final word at its actual last timestamp. A warmth declaration
supplies initial 1 for a public member and 0 otherwise. Public warm 1 final
values are literal 1; initially cold final values are canonical bits 0/1.
Final transient/warm state is discarded when this generation ends. It is
not part of the persisted account/storage trie.

Existing accesses strictly advance timestamps and preserve/modify values
according to their opcode. Actual undo restores namespace 12/13/14 records.
Imported warmth 1 survives message rollback; warmth introduced after mark 0
may return to 0. Declaration final endpoints are after that actual rollback,
not guessed pre-rollback values. Unused keys may close at timestamp 0.

## Definition 3. Authoritative facts (channel flag 101)

The public norm supplies exactly one header per namespace:

`[101, 0, namespace, run, generation]`, namespace∈{12,13,14}.

It also supplies exactly one fact per member of the complete public sets:

* slot: `[101, 1, 13, run, generation, owner[3], slot[4]]`;
* account: `[101, 1, 14, run, generation, owner[3]]`.

The subtype 0/1 distinction is mandatory: an address 0 member cannot collide
with a zero-padded header. Membership facts contain no freely chosen warm
value. Consuming a genuine fact establishes literal initial 1. There is no
public per-key transient value because its initial value is always 0.

All three headers and every member fact must be consumed by complete root
assembly, including unused warm members. Public facts are obtained from a
fixed admitted-message normalization, not copied from declaration hints.

## Definition 4. Unique sorted declaration cursor (channel flag 102)

The twelve-word private cursor is

`[102, namespace, run, generation, havePrevious, previousOwner3, previousKey4]`.

For 14 the previous key is literal 0. For 12/13, order is unsigned numeric
concatenation 160-bit owner followed by slot 256: a 416-bit key. For 14 order is
numeric 160-bit owner. This is high-limb-first numeric comparison, even though
the carriers are low-limb-first. It is not lexicographic low-limb array order.

An anchor consumes its authoritative header and the final cursor, and emits
one initial cursor with havePrevious 0 and literal zero previous fields.
Each declaration consumes one cursor and emits havePrevious 1 with its actual
key. If havePrevious 1 it requires strict key increase. Exact cursor matching
forces the first visit's previous fields to be the anchor's zeros; there is
no expensive conditional mask over those fields. Private garbage there is
a permutation mismatch, not necessarily a local matrix rejection.

The havePrevious bit allows the first key to be 0. There is no key+1
arithmetic, so the all-ones 416-bit key and all-ones account address are valid
last keys. A key cannot be declared twice, even when both resource endpoint
pairs cancel at timestamp 0. Strict order and the single header exclude a
second declaration chain or a closed increasing cycle.

Public warm members and additional observed cold keys use this SAME cursor.
Consequently a public warm key cannot acquire an alternative initial 0
history. If a public member is omitted, its 101 fact remains unmatched;
if it is declared again as cold, strict order fails. No separate public
warm counts are needed: all authoritative member facts must be consumed.

## Definition 5. Physical component interfaces

For 12/13, the cursor input prefix 0…9 is
`[run, g, havePrevious, previousOwner3, previousKey4]`.
For 14 the prefix 0…5 is `[run, g, havePrevious, previousOwner3]`.

| Component | Physical inputs |
| --- | --- |
| `root_transient_anchor` | cursor prefix 10 |
| `root_slot_warmth_anchor` | cursor prefix 10 |
| `root_account_warmth_anchor` | cursor prefix 6 |
| `root_transient_declare` | prefix 10,three-limb owner,slot 4,finalTS,finalWord 4 =22 |
| `root_slot_warmth_cold` | prefix 10,three-limb owner,slot 4,finalTS,finalBit =19 |
| `root_slot_warmth_public` | prefix 10,three-limb owner,slot 4,finalTS =18 |
| `root_account_warmth_cold` | prefix 6,three-limb owner,finalTS,finalBit =11 |
| `root_account_warmth_public` | prefix 6,three-limb owner,finalTS =10 |

Owner tops, havePrevious and finalBit are computed canonical fields at
both relevant ports. Discarded private high bits cannot change the actual
public/resource fields; they are not redundantly pinned to zero. Public
warm final 1 is literal, with no final-value hint. Actual final timestamps
are private witness data and must match complete histories.

## Definition 6. Intended refinement

The intended unproved statement is: for the owned concrete opcode/undo
alphabet and a complete matching public norm, every active history key has
one initial declaration; initial transient values are 0 and initial warmth
is exactly the corresponding public-set indicator. Linked accesses/undo
then implement that initialized state, and the actual final auxiliary
endpoints are retired. Unlisted unaccessed keys need no materialization;
an unlisted accessed key must obtain its canonical initial 0 declaration.

Complete root acceptance must consume all public facts/headers and leave
no namespace 12/13/14 endpoints or cursor 102. This family alone does not
establish persistent roots, output/log claims or compressed commitment
openings. No source proof, example theorem or test suite is introduced.

## Definition 7. Measured matrix cost

| Component | Witness words | Boolean rows | Boolean terms | Sends/receives |
| --- | ---: | ---: | ---: | ---: |
| `root_transient_anchor` | 10 | 0 | 0 | 1/2 |
| `root_slot_warmth_anchor` | 10 | 0 | 0 | 1/2 |
| `root_account_warmth_anchor` | 6 | 0 | 0 | 1/2 |
| `root_transient_declare` | 29 | 418 | 2916 | 2/2 |
| `root_slot_warmth_cold` | 26 | 418 | 2916 | 2/2 |
| `root_slot_warmth_public` | 25 | 418 | 2916 | 2/3 |
| `root_account_warmth_cold` | 14 | 162 | 1124 | 2/2 |
| `root_account_warmth_public` | 13 | 162 | 1124 | 2/3 |

The eleven-component family totals 1,578 Boolean rows and 10,996 terms;
these eight contribute the entire cost. The 416-bit comparison plus two
control rows costs 418 per transient/slot component. The 160-bit comparison
plus two control rows costs 162 per account component. Anchors and all
literal input/history components have zero rows. No variable shift or
256-bit value-selection circuit is used. The maximum message is 15 words.

## Definition 8. Executable evidence and limits

Temporary actual matrix/recipe/port execution closes three admitted CALL
messages: cold success, initially cold REVERT and initially public-warm
REVERT. They contain 109 real opcode visits including TSTORE/TLOAD, warm/
cold SLOAD and SSTORE, warm/cold BALANCE, valid/nonexistent-map/invalid
BLOCKHASH, valid/invalid BLOBHASH and CALLDATALOAD. They use the all-ones
slot key and account address, with input offset 2⁶⁴−9. The complete traces
have 325 visits and 6 genuine distinguished Keccak F visits for their code
catalogue; these declaration components add no hash. Actual rollback
restores transient 0, current persistent 5 and introduced warmth 0, while
public warmth 1 remains 1. Persistent/original values remain an explicitly
external account/storage authentication boundary in these focused traces.

All raw namespace 2/12/13/14/18/19 endpoints are closed, along with genuine
namespace 6 environment, scratch and journal declarations. The expected
89/90/101 multisets match the maintained admitted-message normalizer on the
SAME literal contexts (33/33/35 public packets). This comparison validates
normalization agreement; it is not a compressed commitment opening.

Separate finite declaration boundaries cover numeric cross-limb ordering,
all-ones endpoints, unused public address 0 and public slot members. Five
bad orders/duplicates fail local matrices; fourteen other cases leave
permutation residuals for omitted/false-cold public members, nonzero
transient initialization, malformed warmth finals, fake first/reset
cursors, header/member aliasing, or input/history key/value substitution.
Seven valid boundary cases close. Private index high bits canonicalize
through the public/memory ports and are not claimed to reject locally.

Review artifacts are `/tmp/evm-self-root-auxiliary-workers.json`,
`evm-self-root-auxiliary-costs.csv`, `evm-self-root-auxiliary-focused.json`,
`evm-self-root-auxiliary-frames.json`, `evm-self-root-auxiliary-report.json`,
`evm-self-root-auxiliary-boundary-report.json` and
`evm-self-root-auxiliary-normalization-report.json`. Temporary runtime scripts
are outside source. No new proof or source test files are added.
