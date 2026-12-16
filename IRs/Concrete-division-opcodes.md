# Ordinary integer division and remainder

This family implements EVM DIV04, SDIV05, MOD06 and SMOD07 at the concrete
opcode/stack/code interface. It reuses the existing checked integer callees;
it does not introduce a multiplier backend or proof integration. ADDMOD08,
MULMOD09 and EXP0a remain the next ordinary arithmetic work. They remain in
the full-library goal even though bigint-multiplication precompiles are excluded.

A component is a fixed matrix and its ports; a visit is one instance; a
family is a collection. Four optimistic components pair DIV/MOD or SDIV/SMOD
at two operand widths. One zero-divisor component, one source-failure
component and one completed-next-byte-fault component are shared by all four
opcode bytes. Seven physical IDs therefore cover four additional bytes.

## Definition 1. Word semantics

Let W=2²⁵⁶. A word is an unsigned value in [0,W), represented by four64-bit
limbs, low limb first. Its signed interpretation is s(x)=x when x<2²⁵⁵ and
s(x)=x−W otherwise. Every result below is encoded modulo W.

The numerator n is the top stack word; divisor d is the word immediately
below it. This order matches the EVM, including noncommutative operations.
For d=0, all four operations return0 and do not themselves fault.

For d≠0, DIV returns floor(n/d) and MOD returns n mod d. For signed operations,
let a=|s(n)|, b=|s(d)| and (q,r)=(floor(a/b),a mod b). SDIV restores the
quotient sign sign(s(n))·sign(s(d)); SMOD restores only sign(s(n)). Thus signed
division truncates toward0 and a nonzero signed remainder follows the numerator.

The magnitude2²⁵⁵ is an unsigned value. For min256/−1, q=2²⁵⁵ and the encoded
SDIV result is the specified word2²⁵⁵. No exceptional overflow branch is needed.
Zero magnitudes remain exactly0 when sign restoration is negative.

## Definition 2. Incoming control and successful step

The incoming [control](Concrete-resources.md#execution-control) is

`[2,opcode,run,clock,frame,code,PC,gas,height,codeSize,paidWords]`.

PC points to the byte following the already dispatched opcode. A successful
binary step requires gas≥5 and2≤height≤1024. It immediately subtracts5 gas,
advances clock and PC by one, and reduces height by one. Paid memory is
preserved. Gas32 and height11 are bound canonically at their actual receive
ports; discarded private high bits are not individually pinned.

Namespace3/frame slots height−1 and height−2 hold n and d. Both normal integer
paths read/preserve n and replace d with the result, advancing their histories
to the incoming clock. The popped numerator slot is not deallocated. Raw-code
namespace5/code word floor(PC/32) supplies the actual next opcode byte. An active
read must have prior timestamp < clock. Outside code, the fetched byte is STOP0
and the unused code port is an exact cancelling pair.

Optimistic integer paths emit the actual fetched byte. They cannot complete a
closed library execution through an undefined byte because it has no ordinary
consumer. The dedicated completed-next-fault component implements that case.
No guessed dispatch ID or conformation byte is carried on the control channel.

## Definition 3. Operand-width conformations

`opcode_family_unsigned_divmod_256` and
`opcode_family_signed_divmod_256` accept arbitrary EVM words and use
`integer_divrem256`. Their unsigned magnitude q4/r4 are explicit private
inputs bound to the actual callee through its full receipt.

`opcode_family_unsigned_divmod_64` requires actual stack operands to be
zero-extended unsigned64 values. `opcode_family_signed_divmod_64` requires
actual stack operands to be sign-extended signed64 values. These domains are
checked by the complete canonical operand words at the resource ports,
without384 upper-bit pin rows. Irrelevant private upper limb advice is pruned.
The narrow components call `integer_divrem64` on unsigned magnitudes.

Narrow signed restoration does NOT sign-extend a64-bit result. It conditionally
negates the magnitude in64 bits, and fills the upper192 bits only when the
required result sign is negative AND the magnitude is nonzero. Therefore
SDIV(min64,−1) produces positive2⁶³ with upper192 bits zero. By contrast,
SDIV(min64,1) remains sign-extended min64. This also prevents negative zero.

Each sign/width component pools quotient and remainder. The operation-choice
input supplies bit1 for quotient versus remainder; signedness is static in
these four components. The computed source byte is4|(remainderBit<<1)|signedBit.
Its canonical receive port admits exactly04/06 or05/07. Unused private selector
bits cannot admit another opcode. The wide body remains the fallback when a
narrow domain does not apply.

## Definition 4. Existing pure integer contract

The [integer kernels](Concrete-integers.md#quotient-and-remainder) return both
unsigned quotient and remainder. For a nonzero divisor they enforce qd+r=n
as a DOUBLE-width integer identity and0≤r<d. For zero divisor they normalize
the checked equation to numerator0/divisor1 and hence determine q=r=0.

The64-bit ABI is two arguments→two results. The256-bit ABI is eight limbs→eight
results, numerator4/divisor4→quotient4/remainder4. Signed wrappers use conditional
two's complement before and after that unsigned call. All callee IDs/arities
are statically resolved; no new Rust registry entry is required.

The wrapper's local equations alone do not authenticate its q/r inputs.
Its complete execution includes the actual divrem, double-width product and
32-bit-product visits, with all ordinary receipts balanced. Even an unused
quotient in MOD, or an unused remainder in DIV, remains bound by that receipt.
Host witness advice supplies values; it does not replace these relations.

## Definition 5. Zero-divisor fast conformation

`opcode_family_divmod_zero` consumes a literal-zero divisor record and returns
literal0 for every04–07 byte. The popped numerator is irrelevant, so it is not
read, overwritten or timestamp-advanced. Its existing lifetime/history remains
available to later reuse/declaration. This component has at most two resource
interactions: lower stack slot and next-byte fetch.

It requires genuine gas/height success and a defined actual successor,
including STOP at EOF. There is no integer helper call or q/r hint. A nonzero
actual divisor cannot match its input port. An undefined successor must use
the shared completed-next-fault component, which can handle d=0 too.

## Definition 6. Shared failure cases

`opcode_family_divmod_source_fault` accepts exactly gas<5, height<2 or height>1024
within the admitted gas/height carrier domains. It advances the clock, preserves
PC/height/paidWords and emits zero gas at shared dispatch65536. It reads neither
operand nor code and makes NO integer call. In particular an unaffordable
operation does not pay for a134,623-row arithmetic helper trace.

`opcode_family_divmod_next_fault` requires normal gas/stack success, authenticates
both complete operands, computes the actual result through the general unsigned
magnitude helper, and checks that the fetched successor byte is undefined.
It writes the completed stack result and advances PC/height/clock before emitting
zero-gas65536. Bit0 of its operation choice controls signedness and bit1 chooses
remainder, so one rare component covers all four source bytes. Its general
helper remains expensive even for narrow operands; this rare case does not add
another set of narrow fault IDs.

Both paths use the existing `shared_fault` consumer and ordinary flag16 halt.
No component is allocated to any undefined opcode byte. Clocks cannot wrap;
source failure cannot masquerade as a successful operation or vice versa.

An efficient witness choice first handles source failure, then an undefined
successor, then divisor0, then an eligible narrow domain, and finally the general
domain. The matrices enforce each chosen conformation's conditions; no compiler
is assumed to infer these choices automatically.

## Definition 7. Physical input layout

The four ordinary integer components and completed-next-fault component use:

| Indices | Field |
|---|---|
| 0…7 | run,frame,code,clock,PC,gas,height,codeSize |
| 8…11 | Actual next-fetch code word, EVM limbs |
| 12…15 | Numerator, top stack word |
| 16…19 | Divisor, lower stack word |
| 20/21/22 | Prior numerator/divisor/code timestamps |
| 23 | Reserved former next-dispatch guess, unused |
| 24 | Actual hot paidWords |
| 25 | Operation choice; bit1 remainder, bit0 signed only in next-fault |
| 26/27, narrow | Unsigned magnitude quotient/remainder;28 total inputs |
| 26…29/30…33, wide | Unsigned magnitude q4/r4;34 total inputs |

Source-fault has10 inputs: hot0…7, paidWords8, operationChoice9.
Zero-divisor has17: hot0…7, code8…11, prior divisor/code stamps12/13,
reserved former next guess14, paidWords15, operationChoice16.
Both pooled components reconstruct the source byte from the low two choice bits.
Every hot/resource field retains the existing ABI; there are no new protocol flags.

## Definition 8. Actual costs

| Component | Wrapper rows | Wrapper terms | Witness words | Complete arithmetic rows | Visits before halt |
|---|---:|---:|---:|---:|---:|
| unsigned divmod256 |1090|6041|50|135713|67|
| unsigned divmod64 |898|5273|35|9569|7|
| signed divmod256 |1856|11648|62|136479|67|
| signed divmod64 |1152|6978|39|9823|7|
| completed-next-fault |1896|11824|63|136519|67|
| source-fault |181|858|13|181|1|
| zero-divisor |807|4737|29|807|1|

The seven definitions total7880 wrapper rows/47359 terms. Their largest tuple
is the18-word general integer receipt. The library's52-word maximum is unchanged.
STOP/shared fault adds one zero-row visit to the last column. Other opcode,
declaration and frame costs are separate.

**The general integer backend probably needs improvement.** The complete
division is not a cheap1090-row opcode. The64-bit helper alone costs8671 rows
in6 visits (divrem + wide product + four32×32 products). The256-bit helper alone
costs134623 rows in66 visits (divrem + wide product + sixty-four32×32 products).
These are the existing Boolean integer implementations, reused without adding
a multiplication backend. Narrow operands and divisor0 avoid that wide trace;
the full-width and rare-next-fault costs remain explicit backend review items.

## Definition 9. Concrete execution and refinement boundary

Temporary executions accept89 cases and reject32 malformed cases, using2428
actual visits across the independent accepted traces. They use actual component
matrices and recursive helper frames, including full call receipts, and cover unsigned extrema/zero division,
both signs, min64/−1, min256/−1, signed remainders, stack/gas/clock/timestamp and
source-family boundaries, and malformed unused quotient/remainder hints.
Coordinated fake hints AND fake division advice cannot exploit a wrapped product:
q=2⁶³,d=2,n=0 or q=2²⁵⁵,d=2,n=0 reject the actual double-width equations.
Remainder≥divisor and a false nonzero result for divisor0 also reject.

Twelve real PUSH32→PUSH32→division→STOP/shared-fault traces close all stack histories
with actual scratch declarations. They demonstrate positive2⁶³ narrow output,
the full min256 encoding, source failure without any integer visit, zero-divisor
success without a numerator read, and completed-result preservation before a
next-byte fault. Code histories and incoming control remain explicit owned
opcode-window boundaries; this slice does not claim root message admission.

For later refinement: a closed owned trace with an eligible width case and valid
existing integer relations must implement exactly [Definition1](#definition-1-word-semantics),
charge the stated gas, preserve unrelated resources and satisfy the visit bounds.
The general body covers all words; narrow/zero bodies are overlapping efficient
implementations of their checked subdomains. The combined frontend/exporter/
backend refinement and proof integration remain deferred until efficiency review.
There is no source test/example theorem or new proof in this chunk.

Source: `DivisionOpcodes.lean`; factory `divisionOpcodeWorkers`; focused exporter
`ZoltraakEVM/ExportDivisionOpcodes.lean`. Temporary source/cost/witness/boundary
artifacts are under `/tmp/evm-division-opcode-*` and `/tmp/evm-division-push32-*`.
