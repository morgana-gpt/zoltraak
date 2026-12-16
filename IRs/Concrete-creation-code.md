# Creation initcode and address orchestration

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

This layer connects an admitted CREATE or CREATE2 operation to immutable
initcode loading and address derivation. Four finite metadata components use
the existing [code loader](Concrete-code-loading.md) and
[address service](Concrete-creation-address.md). They perform no RAM access,
gas arithmetic, account update, nonce increment or loop. The layer ends with
a loaded initcode handle and proposed target address, before child entry.

## Definition 1. Admitted creation record

An **admitted creation record** is the following twenty-nine-word tuple:

`[45, run, ticket, clock, opcode, parentFrame, parentCode, resumePC, parentGas, postHeight, codeSize, parentPaid, cachedDispatch, context0, context1, context2, context3, value0, value1, value2, value3, salt0, salt1, salt2, salt3, initOffset, initLength, oldCreatorNonce, parentDepth]`.

| Tuple positions | Meaning |
| --- | --- |
| 0 | channel flag 45. |
| 1–3 | Run, request ticket and resource clock. |
| 4 | Opcode 0xf0 for CREATE or 0xf5 for CREATE2. |
| 5–12 | Suspended parent frame/code handles, successor PC, remaining gas, post-operation stack height, parent code size, paid memory words and cached dispatch. |
| 13–16 | Packed context, low limb first: 160-bit creator address, 64-bit generation and static flag, with the remaining bits reserved. |
| 17–20 | Endowment 256-bit value, low limb first. |
| 21–24 | Salt 256, low limb first; canonical zero for CREATE. |
| 25–26 | Initcode byte offset and length in the parent frame's RAM. |
| 27–28 | Creator nonce before its admitted increment, and parent call depth. |

The owned producer of channel flag 45 has already authenticated and admitted these
fields, including source geometry, gas/stack conditions, account prechecks
and the creator nonce increment. That increment precedes any future child
rollback mark. This layer neither repeats it nor moves it into a child scope.
The stored old nonce supplies CREATE address derivation. Failed prechecks do
not enter this protocol.

## Definition 2. Load-pending record and loader request

A **load-pending record** is `[46]` followed by the complete twenty-eight-field
payload of the [admitted creation record](#definition-1-admitted-creation-record).
All fields retain their positions and values, including the resource clock.

`creation_code_load_start` consumes channel flag 45, emits this private channel flag 46 record
and requests the [code loader](Concrete-code-loading.md#definition-2-code-loading-request-and-fresh-handle):

`[36, run, ticket, clock, initLength, kind, parentFrame, initOffset]`.

For opcode 0xf0, kind is 3: copy and scan initcode without hashing it. For
opcode 0xf5, kind is 1: copy, scan and hash initcode. One pooled component
implements both cases. It forms a canonical opcode 0xf0 or 0xf5 from one
private selection bit and uses that same opcode in the incoming/outgoing
record. Exact resource matching admits only those two opcodes. The kind and
opcode expressions are fixed wire expressions, without Boolean gates.

The caller remains suspended while these requests are outstanding. Parent
RAM bytes must remain stable until the snapshot copy completes. The code
loader allocates its own fresh handle through the existing global channel flag 27
allocator; this metadata layer requests no additional allocation.

## Definition 3. Loader completion and address-pending record

A **scan completion** for CREATE is the six-word tuple

`[44, run, ticket, endClock, initCodeHandle, initLength]`.

A **hashed completion** for CREATE2 is the ten-word tuple

`[40, run, ticket, endClock, initCodeHandle, initLength, initDigest0, initDigest1, initDigest2, initDigest3]`.

Their meaning comes from the loader's
[ready-record definitions](Concrete-code-loading.md#definition-7-code-ready-record).
The joins bind run, ticket and length to the saved
[load-pending record](#definition-2-load-pending-record-and-loader-request).
`helper_CREATE_0xF0_code_load_join` consumes only opcode 0xf0 and channel flag 44;
`helper_CREATE2_0xF5_code_load_join` consumes only opcode 0xf5 and channel flag 40.
The two completion forms cannot substitute for one another.

Both joins require endClock ≥ saved clock. Empty loading can return handle 0
at the same clock. Positive-length progress and nonempty handle validity come
from the owned loader protocol. The joins must not require a strict clock
increase from an empty job or fabricate a new clock for address arithmetic.

An **address-pending record** is channel flag 47 followed by the admitted payload,
with its clock replaced by endClock, and then initCodeHandle. It has thirty
words: the handle is at tuple position 29. Every other admitted field,
including oldCreatorNonce and context, remains unchanged.

## Definition 4. Address request

Each [loader join](#definition-3-loader-completion-and-address-pending-record)
also emits an actual fifteen-word
[address request](Concrete-creation-address.md#definition-2-request-and-reply):

`[41, run, ticket, addressKind, creator0, creator1, creator2, parameter0, parameter1, parameter2, parameter3, initDigest0, initDigest1, initDigest2, initDigest3]`.

The creator is exactly the low 160 bits of the saved context. Its third limb
is the low thirty-two bits of context 2; generation bits sharing that context
carrier are excluded.

For CREATE, addressKind is 0, parameter 0 is oldCreatorNonce and all other
parameter/digest fields are literal zero. The address service constructs
canonical RLP([creator, oldCreatorNonce]) and hashes that short preimage.
There is no initcode digest in this path: CREATE's address does not depend
on the initcode hash.

For CREATE2, addressKind is 1, parameter is the complete saved salt 256 and
initDigest is exactly the digest from the consumed channel flag 40 completion.
The address service hashes 0xff ∥ creator 20 ∥ salt 32 ∥ initDigest 32.
The loader's immutable code handle and actual digest are joined in the same
completion, rather than supplied as unrelated metadata witnesses.

Both address constructions use the existing finalizer and distinguished
Keccak-f component. No new cryptographic circuit is introduced. Computing a
target needs no collision assumption, and this layer imposes no condition
target ≠ creator. Destination account checks remain a later operation.

## Definition 5. Address completion and loaded creation record

An **address completion** is the existing six-word tuple

`[42, run, ticket, target0, target1, target2]`.

`creation_code_address_join` consumes that tuple and its matching
[address-pending record](#definition-3-loader-completion-and-address-pending-record).
Its **loaded creation record** is

`[49] ++ admittedPayloadWithEndClock ++ [initCodeHandle, target0, target1, target2]`.

The result has thirty-three words: position 29 is initCodeHandle, positions
30–32 are the 160-bit target limbs. The last target limb is normalized to thirty-two
bits at the completion/resource ports. The address stages preserve the
loader's endClock. The component neither installs a child frame nor resumes
the parent.

channel flag 49 is the boundary of this implementation. Target warming, destination
collision checks, balance and account writes, child rollback marking, child
entry, initcode execution and runtime-code deployment belong to later stages.
The endowment, retained parent state and parent depth are carried for those
stages; they do not trigger state changes here.

## Definition 6. Ownership and clock invariant

For each run/ticket there is one admitted operation and one outstanding
private continuation. The implementation owns flags 46 and 47 and is the
sole producer of the corresponding channel flag 49 result. channel flag 45 comes only from
the admitted producer; flags 36/40/44 and 41/42 participate in the existing
loader and address protocols. No other component may forge a continuation,
loader completion or address completion in the reserved domain.

Tickets must be unique among outstanding owned jobs. The current execution
domain is serial, so the parent stays suspended through loading and address
completion. Fresh code allocation and the loader's copy/hash ticket rules
retain their existing global invariants. Composition reserves every payload
these channels can emit, plus the existing services' pure-call IDs. There is
no runtime permission primitive or extra per-word marker. channel flag 48 is not used.

The resource clock equals the admitted clock through load start, becomes the
loader endClock at the loader join, and stays there through address completion.
Thus it never decreases. Clock capacity and positive-length resource progress
are obligations of the actual loader implementation. No metadata component reads
or writes a RAM-history word.

## Definition 7. Local input layout and measured costs

`creationCodeWorkers` exports four physical component IDs. A payload position
is one less than its flagged tuple position in
[Definition 1](#definition-1-admitted-creation-record).

| Component | Local scalar inputs | Boolean rows | Boolean terms | Witness words |
| --- | --- | ---:| ---:| ---:|
| `creation_code_load_start` | Admitted payload at 0–27. | 0 | 0 | 28 |
| `helper_CREATE_0xF0_code_load_join` | Saved payload at 0–27; endClock 28; handle 29. | 65 | 450 | 30 |
| `helper_CREATE2_0xF5_code_load_join` | Same 0–29; actual initcode digest at 30–33. | 65 | 450 | 34 |
| `creation_code_address_join` | Address-pending payload at 0–28; target at 29–31. | 0 | 0 | 32 |

Exactly three of these components execute for each admitted operation: start,
the matching loader join and address join. Their total is 65 Boolean rows,
450 terms and 90 witness words for CREATE or 94 for CREATE2. The comparison
uses the complete 64-bit resource clock. All other expressions are wire
selection, field preservation or canonical limb extraction.

The largest metadata tuple is the thirty-three-word channel flag 49 result. Existing
native receipts still determine the larger fifty-two-word bound of the linked
program, so this layer preserves its rounded sixty-four-word bus axis.
Loader, copy, declaration, address finalizer and native permutation costs are
additional; the metadata row count excludes them.

For a positive initcode length N, put W = ceil(N/32) and f = floor(N/136).
Excluding shared copy/declaration visits, the complete loading/address path
uses W+9 visits for CREATE and W+14+2f for CREATE2. This includes the three
metadata visits, loader visits and all actual address/hash callees. CREATE
has one native Keccak-f visit for its short address preimage, with zero
initcode-hash visits. CREATE2 has f+2 native visits: f+1 for initcode and one
for the address. Empty initcode uses seven total visits for either opcode;
the loader supplies its empty completion immediately, and the address service
still performs its one native permutation.

## Refinement statement and composition boundary

The statement to prove is: given an owned canonical
[admitted creation record](#definition-1-admitted-creation-record), stable
parent RAM, sufficient loader clock capacity and valid existing service
implementations, every complete accepted trace emits exactly its corresponding
[loaded creation record](#definition-5-address-completion-and-loaded-creation-record).
That record binds the intended copied byte sequence, its executable bitmap
and property to the computed CREATE/CREATE2 target; it preserves every saved
field except the clock update specified above. The metadata trace has three
visits, preserves unrelated resources and performs no account mutation.
Conversely every admitted request has such a finite trace under those service
and resource assumptions. Refinement proofs remain deferred.

The [root CREATE assembly](Concrete-root-create-assembly.md) links this stage
to the actual loader, copy/scanner, address derivation, constructor and return
components. The [code loader](Concrete-code-loading.md) distinguishes the
scan-only CREATE path from the CREATE2 path that binds the initcode digest.
These implementations provide the interfaces assumed by the refinement
statement above; proving their composition remains deferred.
