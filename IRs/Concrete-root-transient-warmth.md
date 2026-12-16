# Root transient storage and access warmth

## Definition 1. Message boundary

This family closes transient storage and access warmth for one
[clean admitted message](Concrete-root-admission.md#definition-1-scope-and-prelude).
StateRootBefore is after the transaction prelude. That prelude supplies a
fresh generation g and the complete initial warm-address set WA and
warm-slot set WS; transient storage is empty. The family does not derive
those sets from a private trace or implement transaction validation/fees.
The admitted execution gas remains below2³². These declarations change no
gas, execution clock or EVM state value.

WA and WS are authoritative literal PUBLIC/owned admission data, derived
from the same admitted-message context as89 and90. A proof whose public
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

`[1,namespace,owner3,generation,key4,timestamp,value4]`.

Owners are numeric160-bit addresses in three low-first64-bit carriers,
with32 bits in the third. Keys/values retain all256 bits in four low-first
carriers. Namespace12 is transient storage,13 slot warmth and14 account
warmth. Account warmth has literal key0, so it cannot alias arbitrary slot
keys. All frames of this message use the admitted generation g.

A transient declaration supplies initial value0 at timestamp0 and receives
the actual final word at its actual last timestamp. A warmth declaration
supplies initial1 for a public member and0 otherwise. Public warm1 final
values are literal1; initially cold final values are canonical bits0/1.
Final transient/warm state is discarded when this generation ends. It is
not part of the persisted account/storage trie.

Existing accesses strictly advance timestamps and preserve/modify values
according to their opcode. Actual undo restores namespace12/13/14 records.
Imported warmth1 survives message rollback; warmth introduced after mark0
may return to0. Declaration final endpoints are after that actual rollback,
not guessed pre-rollback values. Unused keys may close at timestamp0.

## Definition 3. Authoritative facts101

The public norm supplies exactly one header per namespace:

`[101,0,namespace,run,generation]`, namespace∈{12,13,14}.

It also supplies exactly one fact per member of the complete public sets:

* slot: `[101,1,13,run,generation,owner3,slot4]`;
* account: `[101,1,14,run,generation,owner3]`.

The subtype0/1 distinction is mandatory: an address0 member cannot collide
with a zero-padded header. Membership facts contain no freely chosen warm
value. Consuming a genuine fact establishes literal initial1. There is no
public per-key transient value because its initial value is always0.

All three headers and every member fact must be consumed by complete root
assembly, including unused warm members. Public facts are obtained from a
fixed admitted-message normalization, not copied from declaration hints.

## Definition 4. Unique sorted declaration cursor102

The twelve-word private cursor is

`[102,namespace,run,generation,havePrevious,previousOwner3,previousKey4]`.

For14 the previous key is literal0. For12/13, order is unsigned numeric
concatenation owner160 followed by slot256: a416-bit key. For14 order is
numeric owner160. This is high-limb-first numeric comparison, even though
the carriers are low-limb-first. It is not lexicographic low-limb array order.

An anchor consumes its authoritative header and the final cursor, and emits
one initial cursor with havePrevious0 and literal zero previous fields.
Each declaration consumes one cursor and emits havePrevious1 with its actual
key. If havePrevious1 it requires strict key increase. Exact cursor matching
forces the first visit's previous fields to be the anchor's zeros; there is
no expensive conditional mask over those fields. Private garbage there is
a permutation mismatch, not necessarily a local matrix rejection.

The havePrevious bit allows the first key to be0. There is no key+1
arithmetic, so the all-ones416-bit key and all-ones account address are valid
last keys. A key cannot be declared twice, even when both resource endpoint
pairs cancel at timestamp0. Strict order and the single header exclude a
second declaration chain or a closed increasing cycle.

Public warm members and additional observed cold keys use this SAME cursor.
Consequently a public warm key cannot acquire an alternative initial0
history. If a public member is omitted, its101 fact remains unmatched;
if it is declared again as cold, strict order fails. No separate public
warm counts are needed: all authoritative member facts must be consumed.

## Definition 5. Physical component interfaces

For12/13, the cursor input prefix0…9 is
`[run,g,havePrevious,previousOwner3,previousKey4]`.
For14 the prefix0…5 is `[run,g,havePrevious,previousOwner3]`.

| Component | Physical inputs |
| --- | --- |
| `root_transient_anchor` | cursor prefix10 |
| `root_slot_warmth_anchor` | cursor prefix10 |
| `root_account_warmth_anchor` | cursor prefix6 |
| `root_transient_declare` | prefix10,owner3,slot4,finalTS,finalWord4 =22 |
| `root_slot_warmth_cold` | prefix10,owner3,slot4,finalTS,finalBit =19 |
| `root_slot_warmth_public` | prefix10,owner3,slot4,finalTS =18 |
| `root_account_warmth_cold` | prefix6,owner3,finalTS,finalBit =11 |
| `root_account_warmth_public` | prefix6,owner3,finalTS =10 |

Owner tops, havePrevious and finalBit are computed canonical fields at
both relevant ports. Discarded private high bits cannot change the actual
public/resource fields; they are not redundantly pinned to zero. Public
warm final1 is literal, with no final-value hint. Actual final timestamps
are private witness data and must match complete histories.

## Definition 6. Intended refinement

The intended unproved statement is: for the owned concrete opcode/undo
alphabet and a complete matching public norm, every active history key has
one initial declaration; initial transient values are0 and initial warmth
is exactly the corresponding public-set indicator. Linked accesses/undo
then implement that initialized state, and the actual final auxiliary
endpoints are retired. Unlisted unaccessed keys need no materialization;
an unlisted accessed key must obtain its canonical initial0 declaration.

Complete root acceptance must consume all public facts/headers and leave
no namespace12/13/14 endpoints or cursor102. This family alone does not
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

The eleven-component family totals1,578 Boolean rows and10,996 terms;
these eight contribute the entire cost. The416-bit comparison plus two
control rows costs418 per transient/slot component. The160-bit comparison
plus two control rows costs162 per account component. Anchors and all
literal input/history components have zero rows. No variable shift or
256-bit value-selection circuit is used. The maximum message is15 words.

## Definition 8. Executable evidence and limits

Temporary actual matrix/recipe/port execution closes three admitted CALL
messages: cold success, initially cold REVERT and initially public-warm
REVERT. They contain109 real opcode visits including TSTORE/TLOAD, warm/
cold SLOAD and SSTORE, warm/cold BALANCE, valid/nonexistent-map/invalid
BLOCKHASH, valid/invalid BLOBHASH and CALLDATALOAD. They use the all-ones
slot key and account address, with input offset2⁶⁴−9. The complete traces
have325 visits and6 genuine distinguished Keccak F visits for their code
catalogue; these declaration components add no hash. Actual rollback
restores transient0, current persistent5 and introduced warmth0, while
public warmth1 remains1. Persistent/original values remain an explicitly
external account/storage authentication boundary in these focused traces.

All raw namespace2/12/13/14/18/19 endpoints are closed, along with genuine
namespace6 environment, scratch and journal declarations. The expected
89/90/101 multisets match the maintained admitted-message normalizer on the
SAME literal contexts (33/33/35 public packets). This comparison validates
normalization agreement; it is not a compressed commitment opening.

Separate finite declaration boundaries cover numeric cross-limb ordering,
all-ones endpoints, unused public address0 and public slot members. Five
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
