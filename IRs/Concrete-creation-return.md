# Constructor return and runtime-code deployment

This layer retires an executing constructor after its normal EVM halt.
Six finite workers either roll back its child scope or complete creation,
including actual runtime-code loading and journaled installation. CALL's
[return workers](Concrete-frames.md#definition-7-parent-resumption) are unchanged. The implementation
uses the existing [undo journal](Concrete-storage.md),
[code loader](Concrete-code-loading.md) and distinguished Keccak component;
it contains no interpreter or Boolean cryptographic circuit.

## Definition 1. Constructor retirement interface

A **constructor token** is `[25,run,child,1]`. The final kind 1 distinguishes
this token from CALL's implicit kind 0 under zero padding. Exactly one initial
constructor-return worker consumes the token and its halt record:

`[16,run,child,clock,status,gas,outputOwner,offset,length]`.

Status 0 succeeds, status 1 is REVERT and status 2 is exceptional failure.
The owned halt producer has already paid RETURN/REVERT memory expansion.
Exceptional halts have zero gas and empty output. Empty output uses zero owner
and offset; nonempty output is a stable slice of the retired child's RAM.

The child's three saved parent cells are:

| Cold key | Four-limb value |
| --- | --- |
| 0x110 | (parentFrame, parentCode, parentCodeSize, parentPC). |
| 0x111 | (parentRetainedGas, parentHeight, parentPaid, cachedDispatch). |
| 0x112 | (0, 0, childMark, 1). |

These cells share their current timestamp. Entry initializes child context
0x102 to target160 followed by transaction generation64 and static flag 0;
the child ADDRESS field 0x30 denotes the same target. Reading 0x102 suffices
to recover that target and generation without an additional ADDRESS read.
Refund field 0x103 stores a signed 64-bit delta. The parent result slot at
parentHeight−1 contains the zero reserved by opcode preparation. While the
parent is suspended, no other component may modify that slot.

The owned header invariant supplies gas below 2³², height between 1 and 1024,
paid memory words below 2²¹, a canonical 17-bit cached dispatch, and nonempty
RAM geometry in the admitted 26-bit EVM byte range. Context addresses use
160 bits and generation uses 64 bits. The arithmetic extracts those widths
without repeating hundreds of upper-bit pins on already authenticated data.
The caller/child are distinct allocated frames. These are entry/halt protocol
invariants, not unchecked facts about arbitrary external packets.

## Definition 2. Failure and rollback continuation

`creation_return_failure` pools status 1 and 2. It authenticates the saved
parent cells and old parent returndata descriptor/size, consumes the actual
global journal head, and writes the new returndata fields:

* REVERT installs the complete stable child RAM slice into parent 0x101 and
  its length into 0x3d. No parent output-range copy occurs.
* Exceptional failure installs empty returndata. It returns no child gas.

The parent refund is unchanged and the child refund is discarded. The already
reserved zero result remains untouched, avoiding a redundant stack write.
Parent gas is retained gas plus returned child gas for REVERT, or retained
gas for a fault. A checked 32-bit carry prevents overflow. Cached dispatch
65536 forces gas zero, so the parent will fault on its next dispatch.

A **rollback-pending record** has thirteen words:

`[50,run,child,startClock,dispatch,parentFrame,parentCode,parentPC,parentGas,parentHeight,parentCodeSize,parentPaid,childMark]`.

The failure worker emits this record and the actual rollback cursor

`[9,run,startClock+1,currentHead,childMark,child]`.

The checked head is at least childMark. Existing `revert_word` visits undo
entries in reverse order until `revert_done` emits
`[8,run,child,endClock,childMark]`. `creation_return_after_rollback` joins that
completion to flag 50, requires endClock>startClock, returns
`[21,run,childMark]`, and only then emits the parent hot record at endClock.
Creator nonce and target warmth established outside childMark remain outside
this rollback. The operation does not assume the mark equals the latest head:
constructor and nested-call changes can lie between them.

## Definition 3. Runtime-code acceptance and deposit

For a successful halt, admissible runtime code has length L ≤ 24576. A
nonempty result must not start with byte 0xef. Its code-deposit price is 200L
and is subtracted immediately from the constructor's remaining gas. There is
no further memory-expansion charge. This is the pinned Osaka deployment rule,
without the future Amsterdam state/execution-gas split.

The price uses a fifteen-bit admitted length and twenty-three-bit shifted
additions, zero extended to the 32-bit gas carrier. It does not invoke a
wide integer multiplier. The size comparison still sees all twenty-six
length bits, so an oversized length cannot pass through truncation.

`creation_return_rejected` pools three invalid status-0 cases: oversized code,
insufficient deposit gas and an invalid first byte. It performs the same
failure/rollback protocol as [Definition 2](#definition-2-failure-and-rollback-continuation),
burning all child gas and installing empty parent returndata.

If size or deposit already fails, no source byte is needed. Otherwise the
worker authenticates the first RAM word at index floor(offset/32), extracts
the selected big-endian byte with a bounded five-bit alignment choice and
requires that byte to be 0xef. The active read preserves its value and
advances its timestamp. An inactive source port sends and receives exactly
the same tuple; it needs no undeclared out-of-range RAM word. Thus a private
unread byte cannot independently justify an EF fault. Empty output cannot
enter this rejection worker. The error cases share the same observable fault
result, so a proven gas/size failure needs no extra prefix read.

## Definition 4. Nonempty deployment continuation

`creation_return_deploy_start` accepts status 0 with 1 ≤ L ≤ 24576, adequate
deposit gas and an authenticated non-EF first byte. It consumes the
[constructor token](#definition-1-constructor-retirement-interface), reads the
saved parent/context records, deducts deposit gas, and saves a twenty-word
**deployment-pending record**:

`[51,run,child,ticket,clock,parentFrame,parentCode,parentCodeSize,parentPC,parentRetainedGas,parentHeight,parentPaid,cachedDispatch,childMark,target0,target1,target2,generation,postDepositGas,runtimeSize]`.

Ticket and clock are the incoming halt clock c. The worker requests

`[36,run,ticket,c,L,1,child,offset]`.

The first-byte read occurs at c. The existing snapshot loader starts copying
at c+1, strictly after that read, so no extra metadata clock tick is needed.
The retired child RAM remains stable. The loader allocates a fresh code
handle, copies and scans runtime code, and performs its actual Keccak hash.
No private expected digest replaces that execution.

The loader's completion is

`[40,run,ticket,endClock,codeHandle,L,digest0,digest1,digest2,digest3]`.

`creation_return_install` binds run, ticket and length to flag 51 and requires
endClock≥saved clock. Nonempty loading itself supplies strict progress. The
installation and parent updates happen at endClock, with parent hot control
exposed at endClock+1.

## Definition 5. Account installation and ancestor rollback

At installation, the worker authenticates the current two namespace-16
account fields for the saved target and transaction generation:

| Key | Before | After |
| --- | --- | --- |
| 1 | Actual current raw code hash. | Actual loader digest. |
| 2 | (currentNonce, oldHandle, oldSize, currentExistence). | (currentNonce, newHandle, L, currentExistence). |

The current nonce may have increased through constructor CREATE operations;
it is preserved without an assumption nonce=1. Existing raw hashes and code
metadata are authenticated as they are, including an allowed zero-hash
sentinel. Installation does not assume its previous code fields were empty.
No balance or storage field is written.

The worker consumes the actual global head H, checks H≥childMark and that
H+2 does not overflow, and appends two undo entries at H and H+1. Each entry
uses the shared coupled namespaces 8/9/10 for header, key and previous value.
The header identifies namespace 16, the target160 and its generation64; the
keys are respectively 1 and 2. All three cells in an entry receive the same
new timestamp, and their previous contents/timestamps are authenticated, so
previously rolled-back journal slots may be reused. The outgoing head is H+2.

These entries remain after constructor success. An ancestor rollback can
therefore restore both exact pre-installation fields. Lifecycle created and
destroyed flags are untouched here; root finalization can later delete code
under its own lifecycle rules.

## Definition 6. Successful parent resumption and empty code

Success writes target160 into the authenticated zero result slot, replaces
parent returndata descriptor 0x101 and length 0x3d with zero, and merges the
child's signed refund delta into the authenticated parent refund. A signed
overflow check guards that addition. Parent gas is retained gas plus
post-deposit child gas, with a checked 32-bit carry; cached dispatch 65536
forces its outgoing gas to zero after creation is complete. The parent hot
record uses the saved code, PC, height and paid memory and follows every
active write by one resource clock tick. Returned runtime code is not parent
returndata, and CREATE has no CALL output-range copy.

`creation_return_empty_success` consumes a successful empty halt and its
kind-1 token directly. Deposit is zero. It performs the same result/refund/
returndata resumption, bypassing buffer allocation, copying, hashing and both
installation undo entries. As reference `SetCode` skips an empty result, all
current account hash/metadata remain unchanged, without an always-empty-code
or nonce-1 assumption. Existing authenticated target code fields are preserved.
The mathematical code buffer of the returned empty slice has handle zero and
the known empty hash; no new account-code installation is inferred from that.

## Definition 7. Ownership and resource bounds

The entry/return protocol owns the kind-1 token and saved parent fields.
Private flags 50/51 carry that consumed authorization until rollback or
deployment finishes; another worker must not forge either continuation.
CALL's kind-0 token cannot discharge these consumers. Tickets are unique among
outstanding jobs in the current serial execution domain, and code allocation
and journal declaration retain their shared global invariants. Composition
reserves every possible channel payload and the shared services' pure-call
IDs. No additional permission primitive or flags 52/53 are introduced; raw
Keccak-block flags 64/65 remain reserved elsewhere.

Parent RAM/stack/cold state remain suspended until the emitted hot record.
The reserved zero result invariant justifies omitting its failure write.
Retired child RAM stays live and stable for REVERT data or loader reads.
Timestamp guards cover every active local resource read/update. The source
byte and account fields are actual memory/KV records, not semantic predicates.

For F undone entries, failure uses two retirement workers, F undo visits and
one undo-done visit: F+3 component visits. Invalid successful output uses the
same bound. Empty success uses one worker, no hash and no deployment journal.
For positive runtime length L, put W=ceil(L/32), f=floor(L/136). Nonempty success
uses the two retirement workers plus W+4 loader visits, 2f+4 hash visits and
the shared copy/declaration visits. Thus the total excluding copy/declaration
is W+2f+10. Exactly f+1 distinguished permutations hash the deployed code;
there is no additional cryptographic address calculation at return.

## Definition 8. Factories, input layouts and measured costs

`creationReturnWorkers` exports six physical IDs:

| Worker | Boolean rows | Boolean terms | Witness words |
| --- | ---: | ---: | ---: |
| `creation_return_failure` | 1,117 | 4,743 | 43 |
| `creation_return_rejected` | 1,212 | 6,383 | 50 |
| `creation_return_after_rollback` | 65 | 449 | 14 |
| `creation_return_deploy_start` | 728 | 4,192 | 38 |
| `creation_return_empty_success` | 658 | 4,184 | 45 |
| `creation_return_install` | 1,046 | 6,426 | 94 |

These exclude shared undo, copy, declarations, scanner, padding and native
permutation costs. There is no separate read/write service dispatch. The
largest own tuple is twenty words, below the existing fifty-two-word native
receipt bound and rounded sixty-four-word bus axis.

Failure/rejection local inputs are: halt payload 0–7; saved 110/111 values
8–15; mark 16; coupled saved timestamp 17; parent descriptor/size timestamps
18/19; current head 20; old descriptor 21–24; old size word 25–28. Rejection
adds the first RAM word at 29–32 and its timestamp 33. Rollback join takes
the flag-50 payload at 0–11 and completion clock at 12.

Nonempty deployment start takes the same halt/saved fields at 0–17, followed
by context102 at 18–21, its timestamp 22, first RAM word 23–26 and timestamp 27.

Success-finish uses the flag-51 payload positions 0–18; handle 19; digest
20–23; result timestamp 24; parent returndata timestamps 25/26; parent refund
27 and timestamp 28; child refund 29 and timestamp 30; old parent descriptor
31–34 and size 35–38. Install then takes head 39, old hash 40–43, old metadata
44–47, account timestamps 48/49, two previous undo triples at 50–73, their
coupled timestamps 74/75, and loader completion clock 76.

Empty success uses this shared finish layout with halt clock at 3 and child
gas at 17; it reads halt/token/saved cells directly instead of flag 51. Its
saved timestamp is 39, context102 40–43 and context timestamp 44. Unused local
positions, including the absent digest/handle/target witnesses, are pruned.

## Refinement statements and focused execution

The statements to prove are conditional on the owned entry/halt invariants,
stable retired RAM, declared histories and valid existing service contracts:
failure restores the journal to childMark before resuming, with the specified
gas/returndata and unchanged reserved zero result; empty success preserves
account code and performs the specified parent resumption; nonempty success
installs exactly the accepted output bytes and their actual hash, journals
both previous fields, and permits an ancestor to restore them. Every case
preserves unrelated state and obeys the resource bounds above. Corresponding
finite traces exist given sufficient clocks and declared resources. These
refinement and ownership proofs remain unproved.

Focused temporary executions check empty success, cached-fault dispatch,
nonempty unaligned PUSH-crossword runtime loading/native hashing/install,
REVERT, exceptional failure, EF rejection, insufficient deposit and oversized
code. Actual undo visits restore constructor changes and later undo both
installed fields; six installation-journal cell histories close against the
real journal declaration component. The nonce-preservation case uses current
nonce 7 and an authenticated zero hash, rather than a nonce-1/empty-hash
shortcut. Full tuple boundaries include the token, saved cells, source RAM,
allocator, loader, current head and rollback completions. A fabricated private
EF byte is rejected when linked against a different actual RAM byte. The affected
nonempty path is rerun with minimal prefix-read/copy clock ordering. These
executions provide implementation evidence, not the pending refinement proofs.
No source tests or proof connections are added.

A complete CREATE2 execution also runs a six-opcode constructor
(PUSH0, PUSH0, MSTORE8, PUSH1, PUSH0, RETURN) through the exported kernels.
It deploys one zero byte with the actual runtime digest, advances the creator
nonce from 7 to 8, and resumes the parent at STOP. From 1,000,000 gas it charges
32,008 for CREATE2, 15 for constructor execution and 200 for deposit, returning
967,777 gas. All 58 component visits, including three native Keccak-f visits,
close against code, RAM, stack, cold-frame, account, allocator and journal
boundaries. A complete empty-CREATE execution likewise closes its boundaries
without allocating a constructor frame or hashing initcode. These executions
assume authenticated starting account records; root authentication remains open.
