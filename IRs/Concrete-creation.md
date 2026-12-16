# Concrete CREATE and CREATE2 preparation

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

## Definition 1. Creation preparation

A **creation preparation** is the prefix of CREATE (`0xf0`) or CREATE2
(`0xf5`) that authenticates the parent frame's operands, rejects static
execution, charges the initcode and immediate memory expansion, reserves a
zero result slot, and records the parent's successor. These are concrete
resource-level circuits in the [component catalogue](Concrete.md), implemented
by [CreationOpcodes.lean](../ZoltraakEVM/ZkEvm/Circuit/CreationOpcodes.lean).
They consume one [execution-control record](Concrete-resources.md#execution-control)
and emit one [prepared creation](#definition-6-prepared-creation).

Preparation does not allocate a child, load code, hash an address, update a
nonce, or modify accounts. Later stages complete the creation opcode, as described in the [continuation protocol](#definition-7-creation-continuation-protocol).
The later creation protocol consumes the prepared creation to perform those
operations and eventually resume or halt the parent.

## Definition 2. Operands and result slot

The **creation operands** are full 256-bit stack values. For incoming stack
height h, CREATE reads value at h−1, initcode offset at h−2 and initcode length
at h−3. CREATE2 additionally reads salt at h−4. The value and salt retain all
256 bits. CREATE has canonical salt zero in its prepared creation.

Successful preparation sets postHeight=h−2 for CREATE and h−3 for CREATE2.
The **reserved result slot** is postHeight−1. The read of that slot carries
the zero write inline: CREATE overwrites its length slot, and CREATE2
overwrites its salt slot. CREATE2 preserves its original length record, and
the prepared creation retains its original salt. There is no additional
stack write service or simultaneous second visit to the result key.

An empty initcode length ignores the entire offset, including nonzero upper
bits. The dedicated empty conformation omits the offset read. An unused CREATE
salt record is an exact cancelling pair, with no timestamp or value change.
The pessimistic conformation similarly cancels the offset pair for an empty
range. Active stack keys are distinct; inactive pairs cancel exactly even
when their unconstrained key would alias another record.

## Definition 3. Source admission and gas

A **source admission** checks the parent preparation conditions:

* Incoming gas is strictly below 2³², height is at most 1024, height covers the
  three or four operands, and gas covers the base charge 32000.
* The authenticated context at cold field `0x102` has static bit 224 clear.
  Its representation is 160-bit owner, 64-bit transaction generation, static bit and
  31 zero upper bits.
* The full initcode length L is at most 49152 bytes for either opcode.
* Gas covers the complete initcode price and the exact memory growth.

Let w=ceil(L/32). The **initcode price** is 32000+2w for CREATE and
32000+8w for CREATE2. The additional six gas per word in CREATE2 pays for its
address hash. The rounded word count uses twelve bits and the complete price
uses sixteen bits; no 256-bit multiplication implements this charge.

For a nonempty range (o,L), let r=ceil((o+L)/32). For an empty range let r=0,
independently of o. If m is the old paid extent and C(x)=3x+floor(x²/512), the
memory charge is C(max(m,r))−C(m). It is deducted immediately after the initcode
price. Paid extents use checked 21-bit carriers and admitted nonempty offsets
use 26 bits. The shared `memory_grow` component computes the exact difference;
its narrow multiplication is the existing memory-pricing implementation.

Normal nonempty conformations receive canonical stack records for a 26-bit
offset and a 16-bit length, with all remaining limbs zero. Matching these
records to the actual stack history establishes the bounds without adding
230 separate upper-offset pin rows. The length comparison still enforces
49152. A private word with nonzero discarded bits cannot authenticate the
actual full-width stack word against such a canonical record.

## Definition 4. Conformation and cached successor

A **creation conformation** pools CREATE and CREATE2 into one component ID.
All four physical conformations consume source byte 0xf0 or 0xf5. A canonical
computed receive field binds the CREATE/CREATE2 selector to that actual byte;
no conformation bits are carried on execution control.

| Variant | Component | Accepted preparation |
| --- | --- | --- |
| 1 | `opcode_family_CREATE_0xF0__CREATE2_0xF5_prepare_variant_1` | Nonempty admitted initcode within the already-paid memory extent, with a defined successor. |
| 2 | `opcode_family_CREATE_0xF0__CREATE2_0xF5_prepare_variant_2` | Nonempty admitted initcode requiring actual memory growth, with a defined successor and an exact `memory_grow` receipt. |
| 3 | `opcode_family_CREATE_0xF0__CREATE2_0xF5_prepare_variant_3` | Empty initcode, with a defined successor; no offset read or memory helper. |
| 0 | `opcode_family_CREATE_0xF0__CREATE2_0xF5_prepare_pessimistic` | Failed source admission, or completed source admission with an undefined successor. |

A **cached successor** is the byte at the incoming execution-control PC,
using zero STOP beyond the parent code size. A successful conformation
stores this byte directly and requires it to be defined. The resulting
resumePC is the incoming PC plus one. Thus the
incoming execution-control PC already points to the next byte; this stage
does not refetch the CREATE/CREATE2 opcode itself.

Code namespace 5 is read inline only when source admission completes and the
successor PC is inside the parent code. Otherwise its port is an exact
cancelling pair. All active stack/code timestamps and the context timestamp
are strictly below the opcode clock, and the visits advance them to that
clock. The preparation clock advances once and rejects overflow. A completed
source also checks PC increment overflow.

## Definition 5. Pessimistic source transition

A **pessimistic source transition** uses the same source operands as the normal
transition. If base gas and stack height permit reads, it authenticates the
full original value, length and CREATE2 salt before using the dynamic failure
conditions. For a nonempty original length it also authenticates the full
original offset, even when the later size, price or memory check fails.

The `memory_quote` call receives gas after price and the original full offset
and length only after the preceding checks succeed. An empty range supplies
offset zero. If an earlier check fails, the quote receives zero gas and a zero
range with the old paid extent. Its receipt therefore cannot justify a
geometry failure using an unread private offset. The full length's upper bits
are checked before any successful transition can use its narrowed length.

There are two disjoint outcomes:

* A **failed source** sets sourceFailed=1, gasAfter=0 and canonical zero
  initcode offset/length. It retains the incoming PC, height and paid extent,
  and performs no result overwrite. Reads already performed may advance their
  timestamps, while preserving every stack value. Value and salt fields are
  ignored by the later abort consumer; a base failure need not authenticate
  those operands.
* A **completed source with undefined successor** sets sourceFailed=0 and
  saves the actual charged gas, updated height, paid extent and reserved zero
  result, with cachedDispatch=65536. Creation effects and child execution must
  finish before the parent resumes at this shared fault dispatch. It would be
  incorrect to zero the charged gas or discard those creation effects here.

A completed source with a defined successor is rejected by the pessimistic
component. Undefined bytes have no separate creation component IDs.

## Definition 6. Prepared creation

A **prepared creation** is the following 28-word channel flag 43 record:

`[43, run, ticket, clock, opcode, parentFrame, parentCode, resumePC, gasAfter, postHeight, codeSize, paidWords, cachedDispatch, context0, context1, context2, context3, value0, value1, value2, value3, salt0, salt1, salt2, salt3, initOffset, initLength, sourceFailed]`.

The ticket is the incoming opcode clock, and clock=ticket+1. Context is the
exact authenticated field `0x102`; value and salt use four low-first limbs.
The initcode offset is canonical zero for an empty range or a failed source.
The admitted nonempty offset has 26 bits and admitted length is at most 49152.
The sourceFailed bit means preparation failure, independently of later
creation soft failures such as insufficient balance or excessive depth.

The physical witness inputs to each component have the same 44-word layout:

| Physical words | Meaning |
| --- | --- |
| 0–7 | Run, parent frame, parent code, opcode clock, successor PC, gas, height, code size. |
| 8–11 | Raw word containing the successor byte. |
| 12–15 | Creation value. |
| 16–19 | Initcode offset. |
| 20–23 | Initcode length. |
| 24–27 | CREATE2 salt; an inactive input for CREATE. |
| 28–31 | Context field `0x102`. |
| 32–37 | Previous timestamps for value, offset, length, salt, context and code. |
| 38 | Unused former normal-successor guess slot; pruned from the witness. |
| 39 | Old paid memory words. |
| 40 | Source execution label. |
| 41–43 | Memory helper's gas, extent and failure receipt; unused fields are ignored by conformations without that result. |

The normal length/offset resource records use their checked low carriers;
the pessimistic records use the full original words. The empty conformation
uses a literal zero length record and does not authenticate its ignored
private offset input. The prepared creation is the sole creation continuation;
preparation emits neither parent execution control nor child execution control.

## Definition 7. Creation continuation protocol

The **creation continuation protocol** consumes the prepared creation through
[creator admission](Concrete-creation-entry.md),
[code/address resolution](Concrete-creation-code.md),
[target initialization and constructor launch](Concrete-creation-launch.md),
and [constructor return and deployment](Concrete-creation-return.md). These
stages implement depth/balance/nonce checks, creator nonce increment, address
derivation and collision checks, destination initialization, value transfer,
constructor execution, runtime restrictions, immediate code-deposit gas and
journaled code installation. Their account and code authentication remains
conditional on the root boundary.

The root must supply valid frame/context, stack and parent-code histories,
the initial gas bound, and ownership of the applicable execution labels and
prepared-creation family. Ownership reserves every emitted channel flag 43 payload,
rather than merely installed component IDs. The later consumer must reject
forged or duplicate preparations and must route sourceFailed to the abort
case before using ignored operand fields.

Preparation does not request an initcode hash. In particular, ordinary CREATE
must not hash initcode merely to execute it: its address derivation uses the
creator and nonce. CREATE2 needs an initcode digest for address derivation.
The connected [scan-only loader](Concrete-code-loading.md) executes ordinary
CREATE initcode without computing or claiming a digest. CREATE2 uses the hashed
loader and binds that digest into its address request. The preparation module
itself invokes neither loader nor address hashing.

## Components, cost and refinement statement

The factory `creationPrepareWorkers` provides four component IDs, covering
the two opcode bytes. Their measured costs are:

| Component | Boolean rows | Helper cost |
| --- | ---: | --- |
| Within, variant 1 | 2346 | None. |
| Grow, variant 2 | 2386 | One shared `memory_grow`, currently 3121 rows. |
| Empty, variant 3 | 1715 | None. |
| Pessimistic, variant 0 | 3612 | One shared `memory_quote`, currently 3487 rows. |

The largest tuple has 28 words. A normal nonempty CREATE uses five active
resource visits: value, offset, length/result, context and successor code.
CREATE2 adds its salt/result visit. The empty conformation omits the offset
visit, and an out-of-code successor omits the active code visit. Shared
memory-pricing helpers make no stack or RAM service accesses. No account or
child-launch component cost is included in this table.

The refinement statement to prove is: with owned execution/continuation
channels, closed resource histories and valid memory-helper implementations,
accepted complete preparation traces are exactly the source admission and
pessimistic transitions defined above, preserve all other resource values,
and reserve the stated result slot only when the source completes. Both
directions of this statement and its composition into complete creation are
future Lean proofs; no baseline Boolean refinement proof is claimed here.

The implemented [root CREATE assembly](Concrete-root-create-assembly.md)
links creation preparation to constructor execution, deployment and failure
handling. Local preparation remains conditional on the declared stack,
context, code and memory-helper interfaces; the general refinement statement
above is still open.
