# Concrete CALL-family preparation and entry

## Definition 1. Call preparation

A **call preparation** is the prefix of CALL (`0xf1`), CALLCODE (`0xf2`),
DELEGATECALL (`0xf4`) or STATICCALL (`0xfa`) that authenticates the operand
stack and frame context, expands the caller's memory immediately, and records
its successor. Account resolution and entering the child are separate stages.
The prefix consumes the caller's unique hot-control token and emits one
[prepared call](#definition-3-prepared-call). It emits no child or parent hot
control until a later stage chooses the appropriate transition.

## Definition 2. Arguments and memory

CALL/CALLCODE pop seven full 256-bit words in order: requested gas, target,
amount, input offset, input length, output offset, output length.
DELEGATECALL/STATICCALL pop six, omitting amount and supplying zero there.
The target is truncated to its low 160 bits. Requested gas remains a complete
256-bit value for later forwarding. No amount or requested-gas narrowing is
performed. The last popped output-length slot becomes the zero result slot in
the same inline stack visit, so parent height is `oldHeight−argumentCount+1`.
All active stack words and context field `0x102` are authenticated history
records. There are no stack/memory service calls.

Memory gas is 32 bits, paid words 21 bits, and admitted nonempty byte geometry
26 bits. Empty ranges ignore arbitrary 256-bit offsets and use canonical zero
offsets in [the prepared tuple](#definition-3-prepared-call). For a nonempty
range `(o,n)`, define `r(o,n)=ceil((o+n)/32)`; an empty range has `r=0`.
With `C(w)=3w+floor(w²/512)` and `r=max(r(input),r(output))`, the total exact
charge is `C(max(oldWords,r))−C(oldWords)`. Charging the two expansions in the
reference's output-then-input order gives that same difference by telescoping.
Initial frame gas is strictly less than 2³².

Each argument-count family has three physical conformations:

| Conformation | Accepted prefix |
| --- | --- |
| Within, variant 1 | Stack/context/static checks pass, both ranges fit already-paid memory, and the cached successor is defined. |
| Grow, variant 2 | Those checks pass, actual memory grows, and the cached successor is defined. An ordinary `memory_grow` receipt binds the exact gas and maximum extent. |
| Pessimistic | Preparation fails, or preparation succeeds and the cached successor is undefined. Output/input `memory_quote` receipts bind the full-width classification. |

A normal conformation checks full-word length bounds and checks offset high
bits only for a nonempty range before using its low bits. The grow helper
checks the maximum extent before 21-bit narrowing. Pessimistic preparation
quotes output first, then input only if output succeeded. After an output
failure, the second quote uses the original paid extent and an empty range;
it never feeds an oversized failed quote extent to a 21-bit helper input.
Stack failure and static failure also quote empty ranges with zero gas.
A nonzero CALL amount in a static context fails. CALLCODE follows the project's
reference and has no corresponding static-value prohibition.

## Definition 3. Prepared call

A **prepared call** is the following 33-word flag-28 tuple:

`[28,run,ticket,clock,opcode,parentFrame,parentCode,parentResumePC,gas,parentHeight,parentCodeSize,parentPaidWords,parentDispatch,context0,context1,context2,context3,target0,target1,targetTop32,requested0,requested1,requested2,requested3,amount0,amount1,amount2,amount3,inputOffset,inputLength,outputOffset,outputLength,preFailure]`.

`ticket` is the opcode's incoming clock; `clock=ticket+1`. Context is the exact
256-bit field `0x102`: owner160, transaction generation64, static bit and31
zero high bits. Byte offsets/lengths in the tuple are 26-bit admitted values.
`preFailure` distinguishes an invalid preparation from a valid call whose
successor is undefined. A failed preparation uses gas zero and canonical
empty byte ranges. A successful preparation retains its exact gas and paid
extent.

## Definition 4. Cached successor

A **cached successor** is the authenticated code byte at the incoming PC,
with zero STOP beyond code size. The prefix binds a guessed ordinary 16-bit
dispatch to that byte and records the following byte's PC. Undefined successors
use the pessimistic conformation and record shared fault dispatch 65536.
A valid call with that successor still resolves and executes the child; only
its later parent resumption enters the fault worker with gas zero. There are
no individual undefined-byte component IDs. A preparation that already fails
performs no successor fetch or PC-carry check and carries canonical fault
continuation; its later abort has no parent resumption.

## Definition 5. Resolved call interface

A **resolved call** is a 43-word flag-29 tuple. Its first33 fields match
[the prepared call](#definition-3-prepared-call), with clock, gas and failure
updated by account resolution. Ten appended fields are raw code handle,
raw code size, native flag, normalized delegate scratch address160 (three
limbs), and original target account metadata (four limbs).

Resolution clears parent return descriptor `0x101` and RETURNDATASIZE `0x3d`,
touches/journals account warmth before the child mark, charges exact account
access/value/dead-account gas, and handles at most one delegated-code hop.
A delegate pointing at a precompile selects empty code and native false;
direct precompiles use native entry. This resolution stage is implemented in
separate parent-owned modules, not by a cryptographic oracle in this prefix.
Source code/property authentication remains an explicit boundary obligation.

## Entry continuation

The next batch consumes [resolved calls](#definition-5-resolved-call-interface)
with shared abort, soft failure and entered cases. It will authenticate depth
field `0x104=[depth,0,0,0]`, balance sufficiency and EIP-150 forwarding; allocate
a globally fresh child resource owner through flag27; initialize zero cold
frame declarations and the saved return cells `0x110`–`0x112`; borrow the
suspended parent's RAM as calldata; and journal CALL-only value transfers.
Recipient addition is modulo256, matching the project's `Word` arithmetic;
sender sufficiency remains required even for self-target calls. CALLCODE has
balance/stipend checks but no transfer, and DELEGATECALL inherits caller/value.
This entry batch is not implemented in this initial preparation publication.

## Measured concrete costs and checks

`callPrepareWorkers` returns six added workers covering four opcode bytes:

| Family | Within rows / witness words | Grow rows / witness words | Pessimistic rows / witness words |
| --- | ---: | ---: | ---: |
| CALL/CALLCODE | 3107 / 93 | 3083 / 94 | 4451 / 127 |
| DELEGATECALL/STATICCALL | 2771 / 83 | 2747 / 84 | 4050 / 116 |

The value family has10 inline resource/control slots per side; grow adds one
send and pessimistic adds two sends for helper receipts. The plain family has
one fewer stack record. Maximum tuple size is33. Shared helpers add3121 rows
for one normal growth visit or3487 rows for each of the two pessimistic quotes.
Memory growth remains marked for efficiency improvement. Helpers are not
replicated IDs for each opcode.

Lean build, actual Rust matrices and executable witness recipes pass within,
growth, empty ranges with maximum offsets, static CALLCODE value, static CALL
failure, stack failure, oversized output/input and failed output extents beyond
21 bits. A valid call with undefined successor produces preFailure0 and
cached65536 while retaining its actual gas. Normal conformations reject that
successor; pessimistic rejects a wholly successful defined successor.
No proof integration or test theorem/file was added. General frame/opcode
correctness, entry/root linking and resource bounds remain open.
