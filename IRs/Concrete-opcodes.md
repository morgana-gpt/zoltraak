# Concrete opcode implementation guide

This is the reading guide for the concrete EVM opcode library. The library
implements opcode execution with finite PermCS components: Boolean equations,
explicit resource-history ports, and calls to named arithmetic or cryptographic
components. An opcode can finish in one component visit or suspend while other
components copy bytes, hash data, or execute a child frame.

Start here for terminology and execution flow. Then read a family page in the
[opcode map](#opcode-map), followed by its input layouts and measured costs.
The [implementation catalogue](Concrete.md#implementation-sources) links the
actual Lean circuit constructors and handwritten Rust DSL kernels.

## Component

A **component** is one physical backend matrix, together with its input layout,
permutation ports and witness-generation code. A **visit** supplies one witness
to that component. Repeating a component means making several visits to the
same matrix; it does not allocate more component IDs.

A **component family** is a documented group of related components. For example,
the copy family contains components for different alignments and loop stages.
Source names ending in `Workers` register components; “worker” in older material
means a component, not an agent or an execution thread.

The [Lean component record](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Export.lean#L140-L154)
contains the finite netlist, ports, zero constraints and pure-call receipts.
Most circuit bodies are written in Lean and generate DSL through the shared
[lowering path](Concrete.md#implementation-sources). Integer and compression
kernels also have separately written Rust DSL bodies, linked in that catalogue.

## Opcode step

An **opcode step** is one EVM instruction's transition: its operand/result
changes, gas charge, resource effects and next control state. A step may require
several [component visits](#component). A copy loop visit, for example, is only
part of the copy opcode step.

The live frame is identified by its
[execution-control record](Concrete-resources.md#execution-control). That record
carries the opcode dispatch byte, run and frame identifiers, code handle,
clock, PC, remaining gas, stack height, code size and paid memory word count.
The [hot-context field table](Concrete-resources.md#hot-context-fields-and-widths)
explains each field and distinguishes its value width from its 64-bit carrier.
Here **PC points immediately after the current opcode byte**. A sequential
component fetches the next opcode there; PUSH first skips its immediate bytes.

**Paid memory extent** is the number of RAM words already covered by expansion
gas. It is separate from the maximum RAM size promised by the frame's resource
declaration. Gas is subtracted when an operation requires it; there is no
deferred memory allowance to settle later.

## Conformation

A **conformation** is a checked implementation case of an opcode step. Different
conformations can handle, for example, existing memory versus memory growth,
or warm versus cold storage. A conformation can share a component with other
opcodes when that component checks which opcode it is implementing.

A **successful conformation** performs an opcode whose own success conditions
hold. A **pessimistic conformation** handles a checked current failure or a
completed operation followed by an undefined byte. Many families reserve the
second case for a pessimistic body. Some fast paths, including EXP entries and
the small-modulus ADDMOD/MULMOD body, check it in the same component. Other
families split the two pessimistic cases into separate shared components. The family page states the actual partition.

All conformations for an opcode consume the same dispatch byte. The predecessor
emits the byte it fetched; the witness selects a component whose constraints
accept that byte and case. Suffixes such as `variant_1` and `variant_2` name
implementations. They are not extra bits in the dispatch label. See
[dispatch and opcode sharing](Concrete-control.md#opcode-family).

## Component names

The [opcode name constructors](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/OpcodeNames.lean#L97-L117)
give each opcode component the instruction mnemonic and hexadecimal byte,
with two uppercase hex digits. For example,
`opcode_SUB_0x03_variant_1` implements a successful SUB conformation, and
`opcode_SUB_0x03_pessimistic` implements its exceptional cases. A helper used
only by that instruction carries the same identity:
`helper_SUB_0x03_word_256` is a standalone word-operation helper, and
`helper_EXP_0x0A_multiply_128` is a private EXP arithmetic helper.

A shared body names its complete opcode set, such as
`opcode_family_DIV_0x04__MOD_0x06_unsigned_64`. A contiguous family uses its
endpoints, such as `opcode_family_DUP1_0x80_to_DUP16_0x8F_variant_1`.
The suffix describes a conformation or protocol stage. General services used
by several instruction families, such as the copy engine, memory expansion
and Keccak, retain their service names.

These are catalogue and linker names. The physical component ID, dispatch byte
and channel flags are separate concepts defined [below](#channel-flag-namespace-and-component-id).
The [cost CSV](Concrete-costs.csv) separates `kind`, `name`, `opcode_mnemonic`
and `opcode_hex`. Its `name` column contains the conformation or helper role;
for example, SUB has `opcode,variant_1,SUB,0x03`. A shared body has one row per
opcode, each with the same physical ID and costs. Generic services have blank
opcode columns. The [physical component CSV](Concrete-components.csv) retains
one row per ID, the complete linker name and a `review_status` column. The
[name migration table](Concrete-component-renames.csv) gives the old name, new
name and preserved component ID for name-based callers.

## Unused standalone helpers

An **unused standalone helper** is a Lean-exported component with no explicit
send or receive ports and no incoming named call from any exported component.
These entries include standalone arithmetic and window extractors whose
operations are inlined in the actual opcode or resource components.

The [main cost CSV](Concrete-costs.csv) omits these entries. The
[unused-helper CSV](Concrete-unused-helpers.csv) lists them separately with
`review_status = unused_pure_helper`. The
[full physical inventory](Concrete-components.csv) retains every component and
marks the same status. This is a review filter; the component definitions and
their IDs are preserved.

Components with resource or control ports remain in the main table because
protocol messages can select them without a named pure call. Rust/backend
components also remain: their internal DSL calls are outside this Lean-export
classification. The filter identifies uncalled pure exports, rather than
claiming complete reachability analysis of the EVM program.

The component tool regenerates the three views with `describe-opcodes`,
`describe-unused` and `describe`, respectively. The classification is computed
from exported ports and call targets each time; it is not a fixed exclusion
list.

## Protocol message

A **protocol message** is an ordered tuple matched by the PermCS permutation
relation. Its channel flag selects the protocol, and its payload carries that
protocol's fields. Execution-control records and resource-history records are
protocol messages. Sending a message does not itself execute another opcode;
the matching component visit must consume it under its own constraints.

## Channel flag, namespace and component ID

These numbers have different roles and must be named explicitly:

| Term | Meaning | Example |
|---|---|---|
| Channel flag | First field selecting a permutation-message protocol | Channel flag 2 carries execution control; channel flag 28 carries a prepared CALL. |
| Namespace | Field selecting a resource store inside a history record | Namespace 0 is frame RAM; namespace 3 is the frame stack. Both use history channel flag 1. |
| Dispatch label | Opcode or shared-fault destination carried in execution control | `0x01` selects ADD; 65536 selects shared fault handling. |
| Physical component ID | Index of one matrix in the linked component catalogue | Pure helper receipts use a fixed linked callee ID. |
| Conformation suffix | Name distinguishing implementation cases | A `variant_2` body can implement memory growth. Its meaning is local to that family. |
| Input position | Position in one component's witness-input layout | “Input word 12” identifies a carrier, not a protocol or a component. |

Write “channel flag 29,” “namespace 16,” and “160-bit owner,” rather than joining
a name and a number. A tuple's leading numeric flag is part of its exact layout;
it is not the number of fields in the tuple. In a schematic tuple,
`digest[4]` expands to four low-first 64-bit limbs, and `context[20]` expands to
20 scalar fields. These bracketed counts are payload widths, not channel flags.
Actual source identifiers retain their implementation spelling.
Hexadecimal literals such as `0xc0` and `0x103`, and opcode names such as
`PUSH32` and `DUP1`, also keep their spelling without internal spaces.

The opcode dispatch interface uses PermCS message matching, including checked
witness-dependent labels in shared bodies. The pure-helper call interface uses
constant linked callee IDs. The
[constraint-system description](Concrete.md#constraint-system-level) states the
distinction from the restricted RCS call interface.

## Resource interaction

A **resource interaction** receives a previous timestamped history record and
sends its successor. A read preserves the value; a write replaces it. Active
interactions advance the timestamp. An inactive interaction can send and receive
the identical record, so the pair cancels in the permutation equation.
The [worked EOF-fetch example](Concrete-inactive-interactions.md) gives the
exact code ports, bounds guard, dummy inputs and resulting ADD/STOP control.

Stack, RAM, account and storage accesses are ports inside the opcode component.
There is no separate component visit for each read or write. Declarations close
the initial and final endpoints; journal entries support rollback. The
[resource reference](Concrete-resources.md#memory-history) defines the tuples,
owners, namespaces and lifetime obligations.

## Values and widths

An **EVM word** has 256 bits. A **scalar limb** has 64 bits; four limbs encode
an EVM word, low limb first. Stack operands keep their complete EVM values even
when a successful conformation can use narrower internal arithmetic.

The admitted frame gas is strictly below 2³². Gas arithmetic uses 32 bits,
stack-height arithmetic uses 11 bits, and paid memory extents use 21 bits.
Successful nonempty RAM ranges use checked 26-bit byte geometry. PC and clocks
remain 64-bit carriers with overflow checks. A source offset into an immutable
slice can remain a full EVM word: a large offset can mean zero padding rather
than a small truncated address. The
[width review](Concrete-efficiency.md) explains the bounds and current costs.

## Execution and fault flow

A simple successful component consumes execution control, authenticates its
operands, constrains the result and immediate gas charge, updates the resource
histories, and emits the fetched successor byte with the new control state.
Named pure helper calls add their own visits and matching receipts.

Longer operations save a continuation and give control to a protocol such as
the copy or hash family. Completion must match that continuation before the
frame resumes. CALL and CREATE suspend the parent while the child executes;
their stages are listed below.

Rare faults use shared handling. If the current opcode fails, its pessimistic
case establishes that failure and reaches shared fault handling. If the current
opcode completes but the fetched byte is undefined, its real effects complete
before shared fault handling. Frame failure then invokes the appropriate
rollback/return path. Undefined bytes have no individual component bodies.
See [exceptional opcodes and halt](Concrete-resources.md#exceptional-opcodes-and-halt)
and [frame exit](Concrete-frames.md).

## Opcode map

The implementation links for these families are collected in the
[opcode source index](Concrete.md#opcode-implementation-sources). Each family
page separates the operation and its conditions from protocol layouts and costs.

| Family | Read for |
|---|---|
| [Arithmetic and bitwise operations](Concrete-arithmetic.md) | ADD/SUB, comparisons, bitwise operations, shifts, BYTE/SIGNEXTEND and MUL. |
| [Division and remainder](Concrete-division-opcodes.md) | DIV/MOD/SDIV/SMOD, signed restoration, divisor buckets and zero divisors. |
| [Modular arithmetic](Concrete-modular-opcodes.md) | ADDMOD/MULMOD with the complete unwrapped numerator. |
| [Exponentiation](Concrete-exponentiation.md) | EXP direct cases, arithmetic loop, fixed product calls and visit bounds. |
| [Stack, control and environment](Concrete-control.md) | PUSH/DUP/SWAP, local getters, jumps, environment/history and CALLDATALOAD. |
| [Memory loads and stores](Concrete-memory.md) | MLOAD/MSTORE/MSTORE8, alignment, memory expansion and helper costs. |
| [Byte-copy opcodes](Concrete-copy-opcodes.md) | MCOPY, CODECOPY, CALLDATACOPY and RETURNDATACOPY; the shared [copy engine](Concrete-copy.md) performs movement. |
| [Storage](Concrete-storage.md) | TLOAD/TSTORE and warm/cold SLOAD/SSTORE, pricing, refunds and undo. |
| [Account reads and external code copy](Concrete-account-opcodes.md) | BALANCE/SELFBALANCE, EXTCODESIZE/EXTCODEHASH/EXTCODECOPY and address warmth. |
| [Memory hashing](Concrete-keccak-opcode.md) | KECCAK256 range charging, shared hashing and result resumption. |
| [Logs](Concrete-log-opcodes.md) | LOG0–4, payload snapshots, committed count and rollback. |
| [Frame exits](Concrete-frames.md) | STOP, RETURN/REVERT, shared fault and parent resumption. |
| [Account destruction](Concrete-selfdestruct.md) | SELFDESTRUCT, transfers, lifecycle markers and deletion. |
| [CALL stages](Concrete-calls.md) | Preparation → [account/code resolution](Concrete-call-resolution.md) → child entry → [frame exit and parent resumption](Concrete-frames.md). |
| [CREATE stages](Concrete-creation.md) | Preparation → [creator nonce admission](Concrete-creation-entry.md) → [initcode/address resolution](Concrete-creation-code.md) → [target initialization and launch](Concrete-creation-launch.md) → [deployment and return](Concrete-creation-return.md). |
| Precompiles | [Identity](Concrete-identity.md), [SHA-256/RIPEMD-160](Concrete-hash-precompiles.md), and [BLAKE2F](Concrete-blake2f.md), entered through native CALL control. |

## Costs and proof status

The [catalogue](Concrete.md#implementation-sources) counts physical component
IDs. The [cost CSV](Concrete-costs.csv) reports the cost of one visit, with
several opcode rows for a shared component. Count distinct IDs when summing
physical definitions, or use the [physical component CSV](Concrete-components.csv).
An execution's cost sums the cost of every visit, including pure callees and
loop iterations. Entry-row costs alone do not include those extra visits or
the backend's distinguished Keccak permutation work.

All 149 declared opcode bytes and the four precompile families above have
concrete implementations. Bigint-multiplication precompiles are outside this
profile. Keccak-f remains a distinguished native component. The
[library audit](Concrete-library-audit.md) and
[whole-message interface](Concrete-message-witness.md) describe implementation
coverage and executable compositions. General EVM refinement and the combined
exporter/backend proof remain deferred until efficiency review; local circuit
execution does not establish those theorems.
