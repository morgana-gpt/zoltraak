# Semantic public output and committed logs

This family binds a [settled result (channel flag 88)](Concrete-root-settlement.md#definition-2-settled-result-channel-flag-88)
and the committed LOG prefix to independently fixed public values. It is
below receipt/transaction encoding: no receipt RLP, log-root format, fee
calculation or refund cap is introduced. A component is a fixed matrix and
its ports; a visit is one instance; a family is a collection.

## Definition 1. Semantic public claims

Let b be the actual settled output slice and E[0…N−1] the committed events.
The public summary is (status, unusedGas, refundBits, |b|, Keccak(b), N).
Each event claim is (index, 160-bit address, topicCount, paddedTopics 4,
dataLength, Keccak(data)). Digests and topics are EVM 256-bit word limbs, low
limb first. Every unused topic is zero. The verifier fixes all these values
independently of the private execution witness.

The eleven-word summary packet is

`[95, run, status, unusedGas, refundBits, outputSize, outputDigest4, N]`.

The twenty-eight-word event packet is

`[96, run, index, address[3], topicCount, topics[16], dataLength, dataDigest4]`.

Status retains 88's values 0 success,1 REVERT,2 exceptional failure. Gas is
the actual unused 32-bit execution gas. Refund bits are the raw signed 64-bit
counter on success and zero after failure settlement; they are not capped or
applied to gas. Frame IDs, source owners, offsets and resource clocks are
private. Run identifies this public statement's message instance.

These packets are expected OUTPUTS, not free initial authorization packets.
In particular private 97/98/99 cursors can never serve as public admission.

## Definition 2. Retired committed count

The actual final [committed count](Concrete-log-opcodes.md#committed-log-count)
is the KV record

`[1, 17, run, 0, 0, 0, 0, 0, 0, 0, countTimestamp, N, 0, 0, 0]`.

N fits 32 bits. The output-start component consumes this record and checks
countTimestamp < settledClock. It does not resend 17: the count's history
ends here. [Clean admission](https://github.com/morgana-gpt/zoltraak/blob/5d613731bbdd211b7ce6cd700f72e2f903673810/IRs/Concrete-root-admission.md#definition-3-fresh-frame-and-resource-setup)
produces its initial timestamp 0/value 0 once; actual LOG/rollback visits
connect that producer to this final consumer.

The count selects exactly indices 0…N−1. It is not a private guess of the
number of staged metadata rows. Rollback can leave metadata and snapshots
outside that prefix; those histories close privately without event claims.

## Definition 3. Output hashing and continuation (channel flag 97)

`root_public_output_empty` requires actual outputSize 0, injects known
Keccak(empty), and reads no source bytes. The offset has no access effect,
including an empty slice at the maximum 64-bit offset.

`root_public_output_begin` handles positive size. It sends the existing
[request 32](Concrete-keccak-slices.md#definition-2-hash-request-and-completion)
using the actual 88 namespace, owner, full 64-bit offset and full 64-bit size.
Namespace is canonically 0 RAM or 2 immutable input. No 26-bit restriction is
placed on root output, so root identity can retain a large immutable view.
The shared hash begin checks its nonempty endpoint and positive clock.

The saved eleven-word packet is

`[97, run, frame, ticket, status, gas, refundBits, outputSize, N, namespace, owner]`.

Ticket and hash start clock both equal settledClock. Completion 34 must match
run, ticket, namespace and owner, carries the actual EVM digest, and has
endClock > ticket. `root_public_output_complete` then starts the log cursor
at endClock. Empty output starts it directly at settledClock.

## Definition 4. Log cursor (channel flag 98) and coupled metadata

The fourteen-word cursor is

`[98, run, frame, clock, status, gas, refundBits, outputSize, outputDigest4, N, index]`.

Its initial index is 0. An event component requires index < N. It reads all
six namespace 21 cells at keys 6·index+r,0 ≤ r <6, under owner=run:

| Cell | Actual value |
|---:|---|
| 0 | Zero-extended 160-bit address |
| 1 | `[snapshotOwner, dataLength, topicCount, 0]` |
| 2…5 | Four topic words, unused topics zero |

All six records share one prior timestamp below the cursor clock and are
preserved at that cursor clock. Index arithmetic has 35 bits. Data length
retains the existing LOG 26-bit geometry; this does not narrow root output.
Topic count is at most 4 and address top bits are bound canonically at ports.

The actual owned LOG producer already writes unused topics as zero. The
independently fixed public 96 schema also requires them zero. These same
topic words pass unchanged through metadata, pending 99 and public 96; four
additional 256-bit masks would repeat that condition at a cost of 1024 rows.
The coordinator rejects noncanonical metadata/expected public padding. An
unowned isolated private cursor is not an authorization to fabricate LOGs.

## Definition 5. Event hashing, continuation (channel flag 99) and finish

`root_public_log_empty` binds actual dataLength 0, emits event 96 with the
known empty hash and advances both index and clock by one. It allocates no
owner and launches no hash. Snapshot owner has no access effect here.

`root_public_log_begin` handles positive length and nonzero snapshot owner.
It sends request 32 over RAM namespace 0, the actual immutable snapshot owner,
address 0 and actual dataLength. Its hash clock/ticket is cursorClock+1.
The thirty-six-word pending packet is

`[99, run, frame, ticket, status, gas, refundBits, outputSize, outputDigest4, N, index,`
`address3,topicCount,topics16,dataLength,snapshotOwner]`.

`root_public_log_complete` consumes this packet and exact 34 with namespace 0
and the saved owner. It requires endClock > ticket, emits event 96 with the
actual digest, and emits cursor 98 with index+1 and clock=endClock.

`root_public_finish` requires index=N and only then emits public 95. No
private cursor survives. Thus the public summary cannot close a trace that
omits, duplicates or skips an event. The outer rank is N−index; each nested
hash decreases remaining by 136 and has one final block. No count/resource
cycle is introduced. Every clock increment is checked for wraparound.

There is no source copy or standalone resource-read component. Log snapshots
start at byte 0, so the shared hash engine uses its existing fixed lane-aligned
final components. Arbitrary-offset output can require its generic tail case.
All proof work leaves actual EVM gas unchanged from 88.

## Definition 6. Source ownership and declaration closure

Every nonempty hash uses ticket=startClock. These starts strictly advance
through the serial postsettlement cursor. Composition must exclude another
outstanding/repeated request with the same (run,ticket,namespace,owner).
Source-qualified 34 prevents another owner with the same run/ticket from
supplying the completion. Address/size are bound by the actual 32 and the
pending packet's ownership; they are not repeated in 34. Empty jobs bypass
the service and equal empty byte strings have the same known digest.

The root execution is retired before this reader. Immutable input and LOG
snapshots stay stable. Every actual RAM/input hash read advances its history
timestamp without changing its value. All six visible metadata cells likewise
advance together. Their real declaration producers must therefore promise
the LATER actual final timestamps, rather than the original LOG timestamps.
Unvisited out-of-prefix metadata and orphan snapshots still require their
ordinary private declaration closure.

## Definition 7. Physical input layouts and costs

| Component | Inputs | Layout |
|---|---:|---|
| root_public_output_empty / begin |12| Settled 88 payload 10, count timestamp 10, N 11 |
| root_public_output_complete |15| Pending 97 payload 10, endClock 10, digest 11…14 |
| root_public_log_empty / begin |36| Cursor 98 payload 13, shared old metadata timestamp 13, address 14…16, snapshotOwner 17, length 18, topicCount 19, topics 20…35 |
| root_public_log_complete |40| Pending 99 payload 35, endClock 35, digest 36…39 |
| root_public_finish |13| Cursor 98 payload 13 |

| Component | Boolean rows | Terms | Witness words | Sends | Receives |
|---|---:|---:|---:|---:|---:|
| root_public_output_empty |129|513|13|1|2|
| root_public_output_begin |129|703|14|2|2|
| root_public_output_complete |65|449|16|1|2|
| root_public_log_empty |349|1730|41|8|7|
| root_public_log_begin |410|1999|43|8|7|
| root_public_log_complete |95|539|42|2|2|
| root_public_finish |32|64|13|1|1|

The seven components total 1209 Boolean rows/5997 terms, excluding their
actual shared hash visits. Largest new tuple 36; the existing 52-word maximum
and 64-word rounded bus remain unchanged. A positive L-byte hash has
floor(L/136)+1 native F visits. Empty data has none.

## Definition 8. Executable API and exact open boundary

Run `evm-components CIRCUITS.json root-public JOB.json`.
`root_public::{RootPublicJob,execute,execute_json}` require:

- `settled`: run/frame/clock/status/unused_gas/output_namespace/output_owner/
  output_offset/output_size/refund_bits, denoting actual 88.
- `log_count`: actual final `{timestamp,count}`17 endpoint.
- `metadata`: the exact prefix of `{index,timestamp,address 3,snapshot_owner,
  data_length,topic_count,topics[4][4]}` endpoints.
- `memory`: source `{namespace,owner,index,timestamp,value4}` words.
- `expected`: independently supplied `summary` and ordered `events` with
  the fields of [Definition 1](#definition-1-semantic-public-claims).

Expected claims are NEVER reconstructed from the report. The complete padded
permutation is checked against these caller values. Replacing a public digest,
gas, refund, topic, count or event list causes rejection.

`RootPublicExecution` contains actual frames and a report exposing
`initial_boundary`, `final_boundary`, `validate` and `report_json`. The exact
incoming resources are 88, final 17, the six old metadata endpoints per visible
event, and actual initial touched source words. Outgoing resources are the
independent expected 95/96 plus advanced same-value metadata/source endpoints.
No 17,32/34 or private 97/98/99 survives. Repeated source reads continue the
latest timestamp and retain one external before/after snapshot per word.

This API's readonly interface remains OPEN until composed with genuine
execution/declaration producers. An absent RAM advice word defaults to zero
only as a proposed input endpoint; its actual producer/declaration must still
match that value. Immutable words cannot be omitted. The coordinator does
not manufacture a declaration or trust a digest oracle. Native/hash frames
come from the existing executable slice service and remain in the trace.

## Definition 9. Concrete evidence and remaining scope

Eight complete readonly-interface jobs and 21 malformed cases exercise empty
output, arbitrary-offset RAM, high-offset namespace 2 input, multi-event
prefixes, every topic count, empty/31/32/135/136/137/272-byte boundaries,
incorrect public claims, source/timestamp failures and noncanonical padding.

Three larger traces use actual clean setup, LOG, snapshot copy, RETURN/REVERT/
STOP, root halt transport, settlement, fixed public claims and real namespace 21,
journal and source/snapshot RAM declarations. They close 36/33/13 visits with
2/1/0 native F visits. Visible metadata advances from LOG clock 10 to 17 or 12;
reverted metadata remains private at 10. Eleven boundary mutations reject,
including omitted events, an extra reverted event and declarations closing
prematurely at the LOG timestamp. Remaining setup/entry continuations, stack,
cold-frame and code endpoints are explicit window boundaries: this is not a
claim of a full root-entry execution proof.

An additional actual root identity→settlement→public begin→hash begin trace
retains a 45,812,984,320-byte namespace 2 view near the 64-bit endpoint. It stops
with pending 97/cursor 33 and emits NO 95; no huge hash simulation is claimed.
Source-qualified completion and nonprogressing-clock checks are separate
interface checks.

General refinement proofs, public input/context/environment binding, warm/
transient admission, complete declaration coverage and composition with the
independent public state-root/account program remain caller obligations.
No proof or source-test file is added. No Ethereum receipt or fee semantics
is claimed.

Focused exporter: `ZoltraakEVM/ExportRootPublic.lean`, factory
`rootPublicWorkers`. Evidence is under `/tmp/evm-root-public-*`, including
`workers.json`, `costs.csv`, `report.json`, `composed-report.json`, per-case
frames and `interface-report.json`.
