# Arithmetic and bitwise opcode components

These components implement the arithmetic and bitwise opcode steps listed
below. Read the [opcode guide](Concrete-opcodes.md) for component visits,
conformations, resource interactions and dispatch. Division, modular arithmetic
and exponentiation have [separate descriptions](#related-families).

## Operands and results

Let x be the top stack word and y the word immediately below it. Both are
[256-bit EVM words](Concrete-opcodes.md#values-and-widths). Let s(x) be x when
x < 2²⁵⁵ and x − 2²⁵⁶ otherwise. A binary operation writes its result into y's
slot and reduces the logical stack height by one. A unary operation replaces x
and preserves the height. Popped backing slots are not deallocated.

| Opcode | Result | Gas |
|---|---|---:|
| ADD / SUB | (x + y) mod 2²⁵⁶ / (x − y) mod 2²⁵⁶ | 3 |
| MUL | x·y mod 2²⁵⁶ | 5 |
| LT / GT | 1 when x < y / x > y, otherwise 0 | 3 |
| SLT / SGT | 1 when s(x) < s(y) / s(x) > s(y), otherwise 0 | 3 |
| EQ | 1 when x = y, otherwise 0 | 3 |
| ISZERO | 1 when x = 0, otherwise 0 | 3 |
| AND / OR / XOR | Bitwise conjunction / disjunction / exclusive-or of x and y | 3 |
| NOT | Bitwise complement of x | 3 |
| SHL / SHR | Shift y left / right by x bits, with a zero fill | 3 |
| SAR | Shift y right by x bits, extending its sign bit | 3 |
| BYTE | Byte x of y, counting from its most significant byte; 0 for x ≥ 32 | 3 |
| SIGNEXTEND | Extend the sign of y's low x + 1 bytes; y unchanged for x ≥ 32 | 5 |
| CLZ | Number of leading zero bits in x, including 256 when x = 0 | 5 |

## Successful step and resource ports

A binary component requires 2 ≤ h ≤ 1024; a unary component requires
1 ≤ h ≤ 1024. It authenticates its stack records, subtracts the exact gas
charge, and fetches the next byte using the incoming
[execution-control PC](Concrete-opcodes.md#opcode-step). RAM and the paid memory
extent are unchanged. The clock and sequential PC advance by one without
overflow. A successful conformation requires a defined successor; fetching
beyond the code size yields STOP.

A binary body has two stack interactions and one instruction interaction.
The popped top value is preserved in its backing history, while the lower
value is replaced by the result. A unary body has one stack interaction and
one instruction interaction. Each interaction is an inline pair of history
ports; it does not invoke a separate read/write component.

The common [binary constructor](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L69-L110)
and [unary constructor](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Words.lean#L33-L64)
define these ports and checks.

## Conformations and circuit construction

ADD and SUB use 256-bit ripple arithmetic. Bitwise operations use direct
bit equations. Comparisons return a canonical word containing 0 or 1; signed
comparisons first flip each operand's sign bit before an unsigned comparison.
See the [arithmetic bodies](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L113-L135)
and [comparison/byte bodies](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Words.lean#L10-L31).

Each shift has a conformation for x < 256 and another for x ≥ 256. The first
checks that all but the low eight shift-count bits are zero and uses a bounded
barrel shifter. The second checks that some upper count bit is nonzero and
returns zero, or the sign fill for SAR. A full 256-bit count is never silently
truncated to eight bits.

BYTE and SIGNEXTEND similarly split at x = 32. Their small-index bodies use
five index bits after checking the high bits. Their large-index bodies return
zero or y respectively.

MUL has a general product conformation, a conformation for two operands below
2⁶⁴, and a shared pessimistic body. The
[Lean MUL constructors](https://github.com/morgana-gpt/zoltraak/blob/616a93fb9ca0cbe40d3e58c32c65f54fd079d639/ZoltraakEVM/ZkEvm/Circuit/Integers.lean#L10-L41)
call the [Rust DSL product hierarchy](https://github.com/morgana-gpt/zoltraak/blob/616a93fb9ca0cbe40d3e58c32c65f54fd079d639/src/programs/evm/integer_products.rs#L75-L170)
through fixed callee receipts. The narrow body returns the complete 128-bit
product, zero-extended to an EVM word. Its operand widths are enforced by the
actual stack-port values. See the [narrow MUL layout](Concrete-mul-narrow.md)
and [integer kernel contracts and costs](Concrete-integers.md).

## Pessimistic transition

The [pessimistic arithmetic constructor](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L45-L106)
handles an actual stack/gas failure or a completed operation whose next byte
is undefined. It checks those cases and emits shared-fault dispatch 65536 with
zero gas. A completed operation writes its actual result before that dispatch.
The [fault flow](Concrete-opcodes.md#execution-and-fault-flow) describes the
subsequent frame rollback and return.

## Costs and refinement boundary

The [physical component CSV](Concrete-components.csv) separates standalone pure helpers such as
`helper_ADD_0x01_word_256` from EVM bodies such as
`opcode_ADD_0x01_variant_1`. Both names contain the mnemonic and hexadecimal
opcode byte. The conformation suffix is local to that opcode; it is not a
global component ID. The ADD body has 1,175 Boolean rows. The
[component naming convention](Concrete-opcodes.md#component-names) also covers
helpers and shared opcode bodies.

The [readable cost CSV](Concrete-costs.csv) puts the role, mnemonic and
hexadecimal byte in separate columns and expands shared bodies by opcode.
It omits [unused standalone helpers](Concrete-opcodes.md#unused-standalone-helpers),
including the standalone ADD/SUB/shift/CLZ entries. Their costs remain in the
[unused-helper CSV](Concrete-unused-helpers.csv); the actual opcode bodies
remain in the review table.

The two successful MUL bodies each have 920 local Boolean rows. The general
successful path additionally executes a 50,181-row product call tree; the narrow path executes
a 6,466-row tree. These are per-execution costs, including all product visits,
not extra rows inside the caller's matrix. Full-width products remain marked
for [efficiency review](Concrete-integers.md#execution-cost).

The intended refinement is that balanced visits with valid incoming control,
stack/code histories and helper receipts implement exactly the word result,
gas change, stack change and dispatch described above. The general refinement
proof remains deferred as described in the [opcode guide](Concrete-opcodes.md#costs-and-proof-status).

## Related families

Read [division/remainder](Concrete-division-opcodes.md),
[ADDMOD/MULMOD](Concrete-modular-opcodes.md), and
[EXP](Concrete-exponentiation.md) for their specialized conformations,
witness recipes, helper contracts and complete call-tree costs.
