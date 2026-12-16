# Concrete EXP

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

## Definition 1. Component level and words

This family is at the concrete PermCS level. A **component** is a fixed finite
Boolean matrix with explicit resource ports; a **visit** is one instance of
that component. The family implements EVM byte `0x0a` with a private arithmetic
job. Its visits call the existing replaceable integer-product components.
It introduces no exponentiation oracle, unbounded arithmetic predicate,
emulated EVM call frame or generic linking mechanism. Formal refinements
remain deferred for efficiency review.

A **word** is an unsigned integer modulo 2²⁵⁶, represented by four 64-bit
carriers in low-limb-first order. For the top word `base` and next word
`exponent`, EXP returns base^exponent mod 2²⁵⁶, including 0^0=1. The result
replaces stack slot h−2; the top slot h−1 is popped logically and height
becomes h−1. This is the pinned [Geth operand order](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/vm/instructions.go#L66-L70).

## Definition 2. Source control, gas and histories

**Source control** contains `[run, frame, code, clock, pc, gas, height, codeSize]`.
As in the other opcode components, `pc` points to the successor byte that
this visit must fetch. The source opcode control tag is the actual byte
`0x0a`; conformation selection is implicit in the chosen matrix.

The price is 10+50·byteLength(exponent), between 10 and 1610, as in the
pinned [gas function](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/vm/gas_table.go#L362-L373).
A 32-bit nonzero-byte bitmap determines the 6-bit length. Fee arithmetic
uses 11 bits, gas comparisons/subtraction 32 bits, and height/stack-index
arithmetic 11 bits. Canonical computed words at the ports bind these widths.
PC and clock retain their actual 64-bit overflow checks; code size remains
64-bit. Paid memory is preserved without arithmetic.

A **history record** is the ordinary stack/ROM tuple used by the library.
Every active read has oldTimestamp<clock. A ROM visit outside code has an
identical cancelling pair, so it requires no undeclared source word.
Clocks are positive and the source clock/PC increments cannot wrap.

A successful general entry consumes two stack records and one successor ROM
record. It advances the unchanged popped base record and active ROM record
at clock c, while retaining ownership of the consumed exponent/result slot.
It emits no placeholder result record. Completion sends the one replacement
record at c and resumes hot control at c+1. No hot control for this frame
exists during the arithmetic job. Thus the general path has exactly two
operand interactions and one successor fetch, with no result reread.

Every successful direct component and general entry authenticates the
actual fetched successor. Defined bytes retain gas−price and dispatch the
byte; undefined bytes dispatch shared fault 65536 with gas zero after the
real operation. No guessed successor label or per-fault-byte component exists.

## Definition 3. Private packets and ownership

The **job key** J=`[run, frame, ticket]`, with ticket=c, identifies one live
operation. Frame inclusion avoids assuming numeric clocks are unique across
frames. Monotone per-frame clocks and exclusive hot control prevent key reuse
among outstanding jobs. All packets below belong exclusively to this family;
public admission and unrelated components must not supply them.

In these schematic layouts, `value[4]` expands to four low-first 64-bit
limbs. Counts in brackets describe payload width, not channel flags. The job
key expands to the three explicit fields `run, frame, ticket`.

| Flag | Name | Exact tuple |
| --- | --- | --- |
| 103 | Ready | `[103, run, frame, ticket, stage, remaining[4], accumulator[4], power[4], haveAccumulator]` |
| 104 | Saved | `[104, run, frame, ticket, code, nextClock, nextPC, gasAfter, heightAfter, codeSize, paidMemory, dispatch]` |
| 105 | Multiply | `[105, run, frame, ticket, action, remaining[4], accumulator[4], power[4], haveAccumulator]` |
| 106 | Result | `[106, run, frame, ticket, result[4]]` |

Ready and Multiply have 18 words, Saved 12 and Result 8. Stage 0 means
before processing a bit; stage 1 means after that bit, before square/finish.
Action 0 means accumulator·power, action 1 means power². Stage, action and
haveAccumulator are canonical bits at ports. The arithmetic components touch
no stack, RAM, KV, clock, frame or allocator resources.

General entry creates exactly one Saved and one initialized Ready:
remaining=exponent≥2, accumulator=1, power=base, haveAccumulator=0, stage=0.
Completion consumes matching Saved and Result exactly once, sends the
replacement stack record, and resumes the exact saved control. The result
slot is heightAfter−1 and its timestamp is the ticket. These fields cannot
be supplied by a free result hint without matching the actual Saved record.

## Definition 4. Arithmetic transitions

Write A for accumulator, P for power, R for remaining, and R=2q+δ.

| Component | Transition |
| --- | --- |
| `helper_EXP_0x0A_bit_even` | Stage 0, R>0 even → stage 1, q, unchanged A/P/have |
| `helper_EXP_0x0A_bit_seed` | Stage 0, R odd, have=0, A=1 → stage 1, q, A=P, have=1 |
| `helper_EXP_0x0A_bit_multiply` | Stage 0, R odd, have=1 → Multiply action 0, q,A,P |
| `helper_EXP_0x0A_after_continue` | Stage 1, q>0 → Multiply action 1, q,A,P |
| `helper_EXP_0x0A_after_finish` | Stage 1, q=0, have=1 → Result A |
| `helper_EXP_0x0A_multiply_64`, `helper_EXP_0x0A_multiply_128`, `helper_EXP_0x0A_multiply_256` | Action 0 → stage 1 with A replaced by A·P; action 1 → stage 0 with P replaced by P² |

Even/odd heads are reconstructed in the receive tuples. A malformed externally supplied
head therefore fails exact packet matching; a discarded private hint bit
need not fail a local equation. The unseeded A=1 condition is structural at
even, seed and continue receives. A square inherits it from its owned
continue request and preserves it. No transition can change have from 1 to 0.

The three multiply components share both actions. They call respectively
`integer_mul64_wide` (2→2), `integer_mul128_wide` (4→4), and
`integer_mul256_low` (8→4), using fixed named callees and actual receipts.
The selected factors must fit the narrow width, enforced by canonical
receive reconstruction. A square can preserve a wide accumulator because
it is not a factor. Narrow products retain their complete 128/256-bit
results, zero-extended to a word; they do not prematurely truncate to the
factor width. Wide products return low 256 bits. Product-result hints are
bound through the actual receipt, not accepted by a host arithmetic claim.

## Definition 5. Invariant and termination obligation

At Ready stage 0, A·P^R = base^originalExponent mod 2²⁵⁶. Have=0 implies
A=1 and that no set bit has yet been processed. At stage 1, after selecting
δ, A'=A·P^δ and A'·(P²)^q is the same original value. Finishing at q=0
returns it; otherwise the actual square restores the stage-0 invariant.

A strictly decreasing mathematical natural rank is:

| Packet | Rank |
| --- | --- |
| Ready stage 0, R | 4R+4 |
| Multiply action 0, q | 8q+7 |
| Ready stage 1, q | 8q+3 |
| Multiply action 1, q>0 | 8q+2 |
| Result | 0 |

For the square edge, 8q+2>4q+4 when q≥1, including q=1. All other edges
follow directly from R=2q+δ. The rank is an explanatory invariant, not an
extra runtime Nat predicate, field or counter.

Each arithmetic component consumes one cursor and emits one cursor or
Result. Strict descent prevents a disconnected finite cursor cycle from
creating a result. With no externally admitted private packets, every chain
starts at initialized opcode entry. Actual Saved/Result matching then
prevents cross-job substitution, duplicate completion or a fabricated stack
write. This is the intended refinement/termination argument, not a theorem
already proved by this source. The exclusive flag ownership and valid source
control/resource boundary remain explicit composition assumptions. An isolated
job API can expose the canonical initialized Ready→Result boundary; EVM
composition must link that boundary to the genuine opcode entry/completion.

## Definition 6. Direct cases and genuine source fault

There are eight opcode-side components and eight arithmetic components.
The direct cases avoid wide products:

| Component suffix | Exact case |
| --- | --- |
| `zero_exponent` | Exponent receive literal 0; result 1; no base read |
| `one_exponent` | Exponent receive literal 1; copy actual base |
| `base_bit` | Exponent≥2; base receive `[bit, 0, 0, 0]`; result that bit |
| `power_two` | Exponent∈[2,255]; base receive computed 2^k, k 8; full 16-bit k·exponent gives zero if ≥256, otherwise 2^(k·exponent) |
| `even_large_exponent` | Exponent≥256 from all upper 248 bits; actual even base; result zero |
| `begin` / `resume` | General arithmetic job and its one completion |

Power-two uses only a local bounded 8×8 product and computed one-hot ports.
Larger positive exponents with k>0 are already covered by even-large; base 1
is covered by base-bit. All fast-path range/shape restrictions bind the actual
stack words, including their upper limbs. Valid overlaps produce the same
EVM result; preferred witness selection chooses the cheapest applicable case.

The pooled `opcode_EXP_0x0A_source_abort` admits gas<10, invalid h<2/>1024,
or the exact full-exponent dynamic price exceeding gas. A base gas/height
failure has a cancelling exponent pair. Otherwise the exponent read MUST
advance its authenticated history at c before it can justify a dynamic
failure. Inactive guessed exponent bytes cannot cause a dynamic-only fault.
The source fault preserves PC/height, burns gas and calls no helper or ROM.

## Definition 7. Exact physical input interfaces

`control8` means the [source control](#definition-2-source-control-gas-and-histories).
All carriers are 64-bit; a suffix 4 means four low-first word limbs.

| Component | Input carriers |
| --- | --- |
| source abort, 14 | `[control8, exponent4, exponentTS, paid]` |
| zero, 15 | `[control8, ROM4, exponentTS, codeTS, paid]` |
| one, 20 | `[control8, ROM4, base4, baseTS, exponentTS, codeTS, paid]` |
| base-bit, 21 | `[control8, ROM4, baseBit, exponent4, baseTS, exponentTS, codeTS, paid]` |
| power-two, 18 | `[control8, ROM4, k, exponentByte, baseTS, exponentTS, codeTS, paid]` |
| even-large / begin, 24 | `[control8, ROM4, base4, exponent4, baseTS, exponentTS, codeTS, paid]` |
| resume, 15 | `[Saved11payload, result[4]]` |
| even / continue, 16 | `[run, frame, ticket, remaining[4], accumulator[4], power[4], have]` |
| seed, 11 | `[run, frame, ticket, remaining[4], power[4]]` |
| odd multiply, 15 | `[run, frame, ticket, remaining[4], accumulator[4], power[4]]` |
| finish, 11 | `[run, frame, ticket, accumulator[4], power[4]]` |
| multiply 64/128/256, 19/21/21 | `[run, frame, ticket, action, remaining[4], accumulator[4], power[4], have, product[2/4/4]]` |

The factory is `exponentiationWorkers`; focused source exporter
`ExportExponentiation.lean` emits exactly these 16 named components. The
largest new tuple is 18; the existing global 52-word bound is unchanged.

## Definition 8. Compiled cost and remaining efficiency work

| Component | Witness words | Boolean rows | Boolean terms |
| --- | ---: | ---: | ---: |
| `opcode_EXP_0x0A_source_abort` | 27 | 824 | 3840 |
| `opcode_EXP_0x0A_zero_exponent` | 29 | 846 | 5142 |
| `opcode_EXP_0x0A_one_exponent` | 35 | 940 | 5756 |
| `opcode_EXP_0x0A_base_bit` | 48 | 1679 | 8964 |
| `opcode_EXP_0x0A_power_two` | 57 | 2476 | 14943 |
| `opcode_EXP_0x0A_even_large_exponent` | 50 | 1665 | 8907 |
| `opcode_EXP_0x0A_begin` | 51 | 1679 | 8964 |
| `helper_EXP_0x0A_resume` | 16 | 9 | 53 |
| `helper_EXP_0x0A_bit_even` | 24 | 511 | 1787 |
| `helper_EXP_0x0A_bit_seed` | 11 | 0 | 0 |
| `helper_EXP_0x0A_bit_multiply` | 15 | 0 | 0 |
| `helper_EXP_0x0A_after_continue` | 24 | 512 | 1791 |
| `helper_EXP_0x0A_after_finish` | 11 | 0 | 0 |
| `helper_EXP_0x0A_multiply_64` | 27 | 641 | 2180 |
| `helper_EXP_0x0A_multiply_128` | 32 | 769 | 2820 |
| `helper_EXP_0x0A_multiply_256` | 34 | 769 | 3076 |

The 16 matrices contribute 13,320 local rows and 68,223 terms. There is no
new arithmetic native. The current replaceable [product backend](https://github.com/morgana-gpt/zoltraak/blob/badddd85540907640b91ff4d48096b8d0d155d02/IRs/Concrete-integers.md#L29-L44)
has transitive costs 6,466 rows for full 64, 20,232 for full 128, and
50,181 rows/1,394,066 terms/40 visits for low 256.

For L=bitLength(exponent), H=popcount(exponent), a general job executes
M=(L−1)+(H−1) products: the first selected power replaces A=1 without a
product. Hence M≤510 and the actual protocol visits are 2L+M≤1022.
Including entry/resume and the product call trees gives at most 21,424 visits.
This is O(log exponent) actual work, not an unconditional 256-iteration
circuit. Exponents 0/1 never enter the general opcode job.

Using the measured backend cost, a conservative all-wide product estimate
is 25,592,310 Boolean rows and 710,973,660 terms BEFORE protocol overhead.
With measured local maxima, the row bound is
510·(50,181+769)+256·511+256·512+1,679+9 = 26,248,076.
This is an expensive remaining backend-review item, not an efficiency
completion claim. Narrow selection reduces actual cost where possible.
The real max-exponent/base-3 execution used 12 full 64-bit, 2 full 128-bit and 496
low 256-bit products: 20,938 total visits, 25,530,734 rows and 696,773,542 terms.
No proof coupling or optimized arithmetic-accelerator claim is made.

## Definition 9. Executable evidence and scope

The opcode bodies, arithmetic loop, product dependencies and maintained witness
coordinator are implemented. Executions close the entry/job/resumption boundary
and actual product receipts, including direct cases, dynamic gas failure,
width transitions and completed-successor faults. Arithmetic jobs own their
private channels; an unrelated external packet is not valid admission to them.

The refinement targets are the arithmetic invariant, strict rank decrease,
exact result/fee, and preservation of the saved control and resource histories.
Those statements and a general full-message EXP refinement remain deferred.
The [library audit](Concrete-library-audit.md) describes the completed
implementation milestone; the coordinator below exposes the maintained
arithmetic interface.

## Definition 10. Maintained arithmetic witness coordinator

The Rust module [exponentiation](../src/programs/evm/exponentiation.rs) exposes
`execute`, `execute_json` and the execution report. The command is
`evm-components CIRCUITS.json exp-job JOB.json`. A job contains `run`, `frame`,
`ticket`, `base` and `exponent`; the two words are four low-first 64-bit limbs.
The ticket is positive and the exponent is at least 2, matching general entry.
Exponent 0/1 belongs to the direct opcode components, not this arithmetic API.

The coordinator constructs exactly the initialized [Ready](#definition-3-private-packets-and-ownership)
packet and returns the actual matching Result and all witness frames. The
caller links Ready to the real general-entry send and Result to the actual
Saved/resume pair. Neither packet is an independently admitted public fact;
this API does not authorize injecting private messages into a closed program.

Each loop transition executes its finite matrix and its actual recursively
called product components. Narrow 64/128/256 selection examines the two actual
factors, including P/P for a square with a wider untouched accumulator. A
bounded CPU limb product supplies only the result hint; the complete static
product receipt constrains it. No CPU exponentiation result determines
acceptance, and no extra product proof visit is inserted to compute a hint.

Every invocation must consume its exact incoming cursor and emit one private
successor. The coordinator checks the exact L+H−2 products and 2L+M protocol
visits and closes all private/pure messages against only initialized Ready
and final Result. Reports give result limbs, component visits and product
counts by width. There are no EVM resource/history reads in this subprogram.

Independent Python arithmetic matches 18 maintained-coordinator jobs, including
zero/one bases, random full words, all three product widths and sparse/dense
maximal-width exponents; their 38,071 actual visits close. Four invalid job
boundaries reject. Ten genuine PUSH→EXP→halt/declaration pipelines also
close using this maintained coordinator, with 238 visits and six malformed
fast-case rejections. The example base 3/exponent 7 returns 2187 through four
full 64 products, ten protocol visits and 26 total visits. These executions
verify the recipe/matrix/receipt interface; they add no semantic proof.
