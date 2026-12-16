# Clean message admission and initial code catalogue

## Definition 1. Scope and prelude

This layer begins a clean admitted CALL or CREATE message. It creates a
fresh frame and resource obligations, declares the authenticated environment,
and finishes all initial code-loading jobs before releasing entry resolution.
It is below transaction validation and above the existing opcode/native
components. Later [CALL entry](Concrete-root-call-entry.md) and
[CREATE entry](Concrete-root-creation-entry.md) components perform target
effects, frame initialization and execution launch.

StateRootBefore for this boundary is AFTER the transaction prelude. The
prelude has validated the sender, advanced its nonce, processed code
authorizations, prepared access lists, reset transient storage and charged
intrinsic/upfront gas as appropriate. It has NOT performed the message's
target creation, value transfer or touches. Those effects belong after the
message's journal mark0. No second sender nonce increment belongs here.

The supplied message/environment/input/history/warmth resources are
authenticated public or owned admission inputs. They are not arbitrary
private initializer hints. The clean profile has root depth0/static=false;
nested CALL modes retain their existing behavior. Environment derivations,
including ORIGIN/caller consistency and effective gas price, belong to the
admission contract. Initial warmth includes the post-authorization delegation
destination. A prelude refund baseline remains outside the root frame's
message-local refund delta.

Public input/output/state-root binding remains separate. These components
alone do not establish a fully accepted EVM execution or transaction.

## Definition 2. Message authorization89

The nineteen-word input is

`[89,run,generation,clock,kind,caller3,target3,value4,gas,`
`inputOwner,inputOffset,inputSize]`.

Kind0 is CALL. Kind1 is CREATE, whose input target is literal zero; its
actual target must later come from the real41/42 address derivation.
Caller/target are numeric160-bit addresses in three low-first limbs with
32-bit top words. Value is an EVM Word256. Gas is the full admitted
post-intrinsic budget, strictly below2³²: no CALL opcode fee,63/64 split or
stipend is applied by setup.

The calldata/initcode view is immutable namespace2. Its nonempty endpoint
is checked with a65-bit sum: inputOffset+inputSize<2⁶⁴. CALL length remains
full64-bit, including values outside child RAM geometry. CREATE additionally
checks inputSize≤49152. Empty input may carry an arbitrary input offset;
the outgoing internal view normalizes its owner/offset to zero.

The receive port binds canonical kind/address/gas words. Discarded private
high bits cannot change the actual admitted input. A noncanonical PUBLIC
authorization fails message matching; it need not fail the local matrix.
Initial clock is positive and must have enough actual progress capacity.

## Definition 3. Fresh frame and resource setup

`root_message_begin` consumes89 and the global allocator `[27,nextOwner]`.
It rejects zero/wrapping allocation, reserves nextOwner as the root frame
and returns nextOwner+1. The enclosing allocator contract supplies freshness
across code, frames, buffers and runs; it must not restart privately per run.

Setup emits:

- `[21,run,0]`, the message's initially empty journal head;
- existing scratch demands5 for RAM0, stack3 and cold4;
- existing journal demand24;
- existing scratch demand5 for shared LOG metadata21, owner=run;
- namespace17's initial committed log count0 at timestamp0;
- the internal root continuation91 and catalogue cursor94.

RAM and stack start empty. The private RAM limit has21 bits; stack limit
has11 bits and is at most1024. Cold4 has exclusive limit0x105. Its later
initialization must supply ADDRESS, CALLER, CALLVALUE, calldata/returndata
descriptors, context, refund and depth; no child continuation110…112 is
created here. Frame final-clock promises cover all eventual resource users,
including output reads. Journal/log limits must include cells belonging to
undone entries, rather than only the final committed prefix.

Log metadata has a35-bit exclusive limit because its indices are6·count+r
for a32-bit log count and0≤r<6. The initial count is the existing KV record:
namespace17, owner `[run,0,0]`, generation0, key0, value0. Setup emits this
once per message. LOG payload allocation/declarations remain the LOG and
copy components' responsibility.

Setup emits NO72 or92. In particular no constructor can bypass deployment
validation through the generic root halt adapter. Later CALL frame entry
may emit72; CREATE entry must emit only constructor continuation92, whose
completion consumes the raw halt16 and produces result71 directly.

## Definition 4. Internal root continuation91

The28-word packet is

`[91,stage,run,generation,frame,clock,kind,caller3,target3,value4,gas,`
`inputOwner,inputOffset,inputSize,codeAddress3,codeHandle,codeSize,`
`originalNative,emptyTouchCandidate]`.

Its physical payload inputs, without91, are:

| Indices | Field |
|---|---|
| 0 | stage |
| 1–5 | run,generation,frame,clock,kind |
| 6–8,9–11 | caller3,target3 |
| 12–15 | value4 |
| 16 | gas |
| 17–19 | immutable input owner,offset,size |
| 20–22 | selected code address3 |
| 23–24 | selected code handle/size |
| 25–26 | original-native/empty-touch-candidate bits |

Stage codes are0 CALL resolution,1 delegate resolution,2 CALL effects,
3 CREATE sender,4 CREATE address,5 CREATE target,6 CREATE initcode,
7 frame initialization,8 launch,9 CREATE code-ready, and10 catalogue.
Only catalogue-stage production/release is implemented in this slice.
Code/selection fields begin zero and must later be established by actual
account/code resources. They are not guessed conformation labels.

`rootEntryRecord` and `rootEntryIncoming` construct this literal layout.
Stage components have run at physical input1, not0: generic helpers that
implicitly use input0 as run must not be reused blindly. The supplied
`rootEntryControl`/`rootEntryNativeControl` map the actual fields explicitly.

## Definition 5. Environment authorization90

The46-word input is90,run followed by eleven EVM Word256 values. Their
namespace6 keys are32,3a,41,42,43,44,45,46,48,4a,49 in hexadecimal:
ORIGIN,GASPRICE,COINBASE,TIMESTAMP,NUMBER,PREVRANDAO,GASLIMIT,CHAINID,
BASEFEE,BLOBBASEFEE,BLOBCOUNT.

`root_environment_declare` declares each readonly record under owner=run
at timestamp0 and receives the identical value at a promised final timestamp.
Unused fields close at0. Actual getters must preserve values and strictly
advance timestamps. This is fixed wiring, with zero Boolean rows. Binding
the90 packet and namespace18/19 history values to real public inputs remains
the admission provider's responsibility. The component creates no frame or
execution result.

## Definition 6. Initial code catalogue94

The twelve-word cursor is

`[94,stage,run,frame,clock,remaining32,expectedHandle,expectedSize,hash4]`.

Stage0 has zero expected fields. Setup produces it alongside91 stage10.
The private remaining count fixes a finite number of nonempty code jobs.
Empty code needs no job or manifest. Its existing namespace7/key0 property
authorization `[36,0,0,finalPropertyTimestamp,0,2,0,0]` must be supplied
ONCE GLOBALLY by the enclosing bootstrap, never per empty job or message.

`root_catalogue_request` requires remaining>0 and positive expected handle/
size. It emits the actual direct code request

`[36,run,clock,clock,expectedSize,0,0,0]`

and stage1 cursor holding the expected handle/size/hash. Private claims are
checked against the real loader/native hash, rather than trusted as code.
The loader's global27 allocation, scanner, bitmap/properties, source-qualified
hash completion and retained manifest protocols remain unchanged.

`root_catalogue_join` consumes stage1 and the exact linear completion

`[40,run,requestClock,endClock,expectedHandle,expectedSize,expectedHash4]`.

It requires endClock>requestClock, decrements remaining and emits stage0
with clock=endClock. Only positive-size jobs exist, so strict progress is
appropriate. There is one consumer for every40; readonly account manifest
readers do not duplicate this linear result.

`root_catalogue_finish` consumes stage0/count0 and91 stage10 with the same
run/frame. It checks the final catalogue clock is not before admission and
releases CALL resolution stage0 or CREATE sender stage3 at that clock.
Therefore all initial40 joins dominate execution. Existing creation clients
use actual halt clocks as tickets; a later runtime halt clock must exceed
these earlier initial-image tickets, preventing numeric-ticket swaps.

The loop rank is remaining, with one request/join pair per job. Neither a
private zero-count hint nor a forged early finish supplies the missing94
cursor. Code availability and account binding also require the genuine
manifests used by the existing account terminals.

## Definition 7. Physical inputs and costs

`root_message_begin` inputs0…17 are89's payload. Inputs18…25 are allocator
nextOwner,RAMlimit21,stackLimit11,frameFinalClock,journalLimit64,
journalFinalClock,catalogueCount32,logMetadataLimit35.

`root_environment_declare` inputs0…44 are90's payload;45…55 are the eleven
readonly final timestamps. Catalogue request inputs0…10 mirror94's payload;
11…16 are the next expected handle,size,hash4. Join inputs0…10 mirror its
pending cursor and11 is actual40.endClock. Finish inputs0…26 mirror91's
catalogue payload and27 is the completed catalogue clock.

| Component | Inputs | Witness words | Boolean rows | Terms | Sends | Receives |
|---|---:|---:|---:|---:|---:|---:|
| root_message_begin |26|41|928|4203|10|2|
| root_environment_declare |56|56|0|0|11|12|
| root_catalogue_request |17|13|160|634|2|1|
| root_catalogue_join |12|13|127|754|1|2|
| root_catalogue_finish |28|28|65|450|1|2|

The five components total1280 Boolean rows/6041 terms, excluding actual
code-loading/hash visits. Their largest message is46 words; the existing
native52-word axis remains unchanged. Factory identifiers are
`rootAdmissionWorkers` (two) and `rootCodeCatalogueWorkers` (three).

## Definition 8. Executable checks and remaining work

The source builds. Eight valid temporary cases close38 actual visits,
including two genuine initial code loaders, actual native Keccak receipts,
a PUSH crossing a code word, strict catalogue clocks, and environment
declaration→actual ORIGIN getter→STOP. CALL input beyond2²⁶, high source
addresses, an empty view at the maximum offset, and maximum CREATE initcode
size are admitted by the appropriate bounded geometry.

Twenty-two malformed cases reject through actual local equations or complete
padded resource boundaries: allocator/clock/stack/input-range/CREATE-size
failures, false catalogue hashes, wrong environment authorization/timestamps,
early catalogue finish, noncanonical public kind/gas/address/CREATE target,
zero-count/zero-handle/zero-size requests and nonprogressing completion clocks.

The source has no proofs or source-test files. Evidence is under
`/tmp/evm-root-admission-{workers,linked,report,interface-report,frames}.json`
and `/tmp/evm-root-admission-costs.csv`.

This slice ends with an owned91 continuation and explicit declaration/log
counter obligations. Target resolution/effects, actual cold initialization,
root CALL/native launch and the CREATE one-copy scan-only bridge remain the
next entry stages. Constructor completion is a separate direct71 producer;
existing71→88 settlement does not authenticate the public answer by itself.
Root input/history/warm/transient binding, full declaration/coverage closure,
output bytes/log-prefix binding and public StateRootBefore/After claims must
still be joined by the enclosing program. A future transaction fee epilogue,
if present, must precede the account-terminal cutoff for World clearing.
