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
message's journal mark 0. No second sender nonce increment belongs here.

The supplied message/environment/input/history/warmth resources are
authenticated public or owned admission inputs. They are not arbitrary
private initializer hints. The clean profile has root depth 0/static=false;
nested CALL modes retain their existing behavior. Environment derivations,
including ORIGIN/caller consistency and effective gas price, belong to the
admission contract. Initial warmth includes the post-authorization delegation
destination. A prelude refund baseline remains outside the root frame's
message-local refund delta.

Public input/output/state-root binding remains separate. These components
alone do not establish a fully accepted EVM execution or transaction.

## Definition 2. Message authorization (channel flag 89)

The nineteen-word input is

`[89, run, generation, clock, kind, caller[3], target[3], value[4], gas,`
`inputOwner,inputOffset,inputSize]`.

Kind 0 is CALL. Kind 1 is CREATE, whose input target is literal zero; its
actual target must later come from the real 41/42 address derivation.
Caller/target are numeric 160-bit addresses in three low-first limbs with
32-bit top words. Value is an EVM 256-bit word. Gas is the full admitted
post-intrinsic budget, strictly below 2³²: no CALL opcode fee,63/64 split or
stipend is applied by setup.

The calldata/initcode view is immutable namespace 2. Its nonempty endpoint
is checked with a 65-bit sum: inputOffset+inputSize<2⁶⁴. CALL length remains
full 64-bit, including values outside child RAM geometry. CREATE additionally
checks inputSize≤49152. Empty input may carry an arbitrary input offset;
the outgoing internal view normalizes its owner/offset to zero.

The receive port binds canonical kind/address/gas words. Discarded private
high bits cannot change the actual admitted input. A noncanonical PUBLIC
authorization fails message matching; it need not fail the local matrix.
Initial clock is positive and must have enough actual progress capacity.

## Definition 3. Fresh frame and resource setup

`root_message_begin` consumes 89 and the global allocator `[27, nextOwner]`.
It rejects zero/wrapping allocation, reserves nextOwner as the root frame
and returns nextOwner+1. The enclosing allocator contract supplies freshness
across code, frames, buffers and runs; it must not restart privately per run.

Setup emits:

- `[21, run, 0, 0]`, the message's initially empty journal head;
- existing scratch demands 5 for RAM (namespace 0), stack (namespace 3) and cold frame fields (namespace 4);
- existing journal demand 24;
- existing scratch demand 5 for shared LOG metadata 21, owner=run;
- namespace 17's initial committed log count 0 at timestamp 0;
- the internal root continuation 91 and catalogue cursor 94.

RAM and stack start empty. The private RAM limit has 21 bits; stack limit
has 11 bits and is at most 1024. Cold 4 has exclusive limit 0x105. Its later
initialization must supply ADDRESS, CALLER, CALLVALUE, calldata/returndata
descriptors, context, refund and depth; no child continuation 110…112 is
created here. Frame final-clock promises cover all eventual resource users,
including output reads. Journal/log limits must include cells belonging to
undone entries, rather than only the final committed prefix.

Log metadata has a 35-bit exclusive limit because its indices are 6·count+r
for a 32-bit log count and 0≤r<6. The initial count is the existing KV record:
namespace 17, owner `[run, 0, 0]`, generation 0, key 0, value 0. Setup emits this
once per message. LOG payload allocation/declarations remain the LOG and
copy components' responsibility.

Setup emits NO 72 or 92. In particular no constructor can bypass deployment
validation through the generic root halt adapter. Later CALL frame entry
may emit 72; CREATE entry must emit only constructor continuation 92, whose
completion consumes the raw halt 16 and produces execution result (channel flag 71) directly.

## Definition 4. Internal root continuation (channel flag 91)

The 28-word packet is

`[91, stage, run, generation, frame, clock, kind, caller[3], target[3], value[4], gas,`
`inputOwner,inputOffset,inputSize,codeAddress3,codeHandle,codeSize,`
`originalNative,emptyTouchCandidate]`.

Its physical payload inputs, without 91, are:

| Indices | Field |
|---|---|
| 0 | stage |
| 1–5 | run,generation,frame,clock,kind |
| 6–8,9–11 | caller 3,target 3 |
| 12–15 | value 4 |
| 16 | gas |
| 17–19 | immutable input owner,offset,size |
| 20–22 | selected code address 3 |
| 23–24 | selected code handle/size |
| 25–26 | original-native/empty-touch-candidate bits |

Stage codes are 0 CALL resolution,1 delegate resolution,2 CALL effects,
3 CREATE sender,4 CREATE address,5 CREATE target,6 CREATE initcode,
7 frame initialization,8 launch,9 CREATE code-ready, and 10 catalogue.
Only catalogue-stage production/release is implemented in this slice.
Code/selection fields begin zero and must later be established by actual
account/code resources. They are not guessed conformation labels.

`rootEntryRecord` and `rootEntryIncoming` construct this literal layout.
Stage components have run at physical input 1, not 0: generic helpers that
implicitly use input 0 as run must not be reused blindly. The supplied
`rootEntryControl`/`rootEntryNativeControl` map the actual fields explicitly.

## Definition 5. Environment authorization (channel flag 90)

The 46-word input is 90,run followed by eleven EVM 256-bit word values. Their
namespace 6 keys are 32,3a,41,42,43,44,45,46,48,4a,49 in hexadecimal:
ORIGIN,GASPRICE,COINBASE,TIMESTAMP,NUMBER,PREVRANDAO,GASLIMIT,CHAINID,
BASEFEE,BLOBBASEFEE,BLOBCOUNT.

`root_environment_declare` declares each readonly record under owner=run
at timestamp 0 and receives the identical value at a promised final timestamp.
Unused fields close at 0. Actual getters must preserve values and strictly
advance timestamps. This is fixed wiring, with zero Boolean rows. Binding
the 90 packet and namespace 18/19 history values to real public inputs remains
the admission provider's responsibility. The component creates no frame or
execution result.

## Definition 6. Initial code catalogue (channel flag 94)

The twelve-word cursor is

`[94, stage, run, frame, clock, remaining32, expectedHandle, expectedSize, hash[4]]`.

Stage 0 has zero expected fields. Setup produces it alongside 91 stage 10.
The private remaining count fixes a finite number of nonempty code jobs.
Empty code needs no job or manifest. Its existing namespace 7/key 0 property
authorization `[36, 0, 0, finalPropertyTimestamp, 0, 2, 0, 0]` must be supplied
ONCE GLOBALLY by the enclosing bootstrap, never per empty job or message.

`root_catalogue_request` requires remaining>0 and positive expected handle/
size. It emits the actual direct code request

`[36, run, clock, clock, expectedSize, 0, 0, 0]`

and stage 1 cursor holding the expected handle/size/hash. Private claims are
checked against the real loader/native hash, rather than trusted as code.
The loader's global 27 allocation, scanner, bitmap/properties, source-qualified
hash completion and retained manifest protocols remain unchanged.

`root_catalogue_join` consumes stage 1 and the exact linear completion

`[40, run, requestClock, endClock, expectedHandle, expectedSize, expectedHash4]`.

It requires endClock>requestClock, decrements remaining and emits stage 0
with clock=endClock. Only positive-size jobs exist, so strict progress is
appropriate. There is one consumer for every 40; readonly account manifest
readers do not duplicate this linear result.

`root_catalogue_finish` consumes stage 0/count 0 and 91 stage 10 with the same
run/frame. It checks the final catalogue clock is not before admission and
releases CALL resolution stage 0 or CREATE sender stage 3 at that clock.
Therefore all initial 40 joins dominate execution. Existing creation clients
use actual halt clocks as tickets; a later runtime halt clock must exceed
these earlier initial-image tickets, preventing numeric-ticket swaps.

The loop rank is remaining, with one request/join pair per job. Neither a
private zero-count hint nor a forged early finish supplies the missing 94
cursor. Code availability and account binding also require the genuine
manifests used by the existing account terminals.

## Definition 7. Physical inputs and costs

`root_message_begin` inputs 0…17 are 89's payload. Inputs 18…25 are allocator
nextOwner,RAMlimit 21,stackLimit 11,frameFinalClock,journalLimit 64,
journalFinalClock,catalogueCount 32,logMetadataLimit 35.

`root_environment_declare` inputs 0…44 are 90's payload;45…55 are the eleven
readonly final timestamps. Catalogue request inputs 0…10 mirror 94's payload;
11…16 are the next expected handle,size,hash 4. Join inputs 0…10 mirror its
pending cursor and 11 is actual 40.endClock. Finish inputs 0…26 mirror 91's
catalogue payload and 27 is the completed catalogue clock.

| Component | Inputs | Witness words | Boolean rows | Terms | Sends | Receives |
|---|---:|---:|---:|---:|---:|---:|
| root_message_begin |26|41|928|4203|10|2|
| root_environment_declare |56|56|0|0|11|12|
| root_catalogue_request |17|13|160|634|2|1|
| root_catalogue_join |12|13|127|754|1|2|
| root_catalogue_finish |28|28|65|450|1|2|

The five components total 1280 Boolean rows/6041 terms, excluding actual
code-loading/hash visits. Their largest message is 46 words; the existing
native 52-word axis remains unchanged. Factory identifiers are
`rootAdmissionWorkers` (two) and `rootCodeCatalogueWorkers` (three).

## Definition 8. Executable checks and remaining work

The source builds. Eight valid temporary cases close 38 actual visits,
including two genuine initial code loaders, actual native Keccak receipts,
a PUSH crossing a code word, strict catalogue clocks, and environment
declaration→actual ORIGIN getter→STOP. CALL input beyond 2²⁶, high source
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

This slice ends with an owned 91 continuation and explicit declaration/log
counter obligations. Target resolution/effects, actual cold initialization,
root CALL/native launch and the CREATE one-copy scan-only bridge remain the
next entry stages. Constructor completion is a separate direct 71 producer;
existing 71→88 settlement does not authenticate the public answer by itself.
Root input/history/warm/transient binding, full declaration/coverage closure,
output bytes/log-prefix binding and public StateRootBefore/After claims must
still be joined by the enclosing program. A future transaction fee epilogue,
if present, must precede the account-terminal cutoff for World clearing.
