# Concrete ADDMOD and MULMOD

## Definition 1. Abstraction and result

These are finite pure integer components and concrete EVM opcode components
with ordinary resource ports. They continue the concrete matrix/recipe
library below deterministic EVM semantics. They do not introduce a semantic
integer oracle, a new native integer relation or a general compiler pass.
Formal refinement/proof coupling remains deferred for efficiency review.

For unsigned n-bit a,b,m, n∈{64,256}, define ADDMOD(a,b,0)=MULMOD(a,b,0)=0.
For m>0 their answers are (a+b) mod m and (a·b) mod m, using the complete
integer sum/product. The EVM stack itself retains 256-bit words; 64-bit
conformations are valid only when the actual operands have zero upper limbs.

For example, a=b=m=2²⁵⁶−1 gives 0 for both operations. Wrapping the sum to 256
bits before reduction would give 2²⁵⁶−2; wrapping the product would give 1.
Neither wrapped numerator is accepted by these implementations.

## Definition 2. Pure helper interfaces

| Component | Scalar inputs | Scalar outputs | Internal advice |
| --- | ---: | ---: | ---: |
| `integer_addmod64` | `[a,b,m]` | `[r]` | `[q,r]`, 2 words |
| `integer_addmod256` | `[a4,b4,m4]` | `[r4]` | `[q4,r4]`, 8 words |
| `integer_mulmod64` | `[a,b,m]` | `[r]` | `[qLow,qHigh,r]`, 3 words |
| `integer_mulmod256` | `[a4,b4,m4]` | `[r4]` | `[q8,r4]`, 12 words |

Every carrier is 64-bit; multiword values are low-limb-first. Quotients are
internal advice, never returned. The four advice sites are respectively
`evm_addmod64`, `evm_addmod256`, `evm_mulmod64`, `evm_mulmod256`.

The original six integer helpers retain their order, signatures and relative
IDs. Four internal product helpers follow them. `circuit::compile` appends
these four modular helpers next and passes the actual
IDs of `integer_mul64_wide`/`integer_mul256_wide`. Existing named call linking
resolves opcode calls; no fixed absolute component IDs are guessed.

## Definition 3. Normalization and exact relation

Let active mean m≥2. Define d=m and P equal to the exact sum/product when
active; otherwise set d=1 and P=0. In either case enforce q·d+r=P and r<d.
For m∈{0,1} this uniquely gives q=r=0. This also avoids an unrepresentable
n-bit ADD quotient when the original divisor is 1, while returning the right
EVM remainder.

For ADD, q has n bits. Since m≥2 and a+b≤2ⁿ⁺¹−2, a valid q fits that width.
One existing wide multiplication computes q·d. The implementation adds r
and compares every 128/512 reconstructed bit with the exact 65/257-bit sum,
padded with zeros. No carry of the original addition is discarded.

For MUL, q has 2n bits and is split into qLow +2ⁿ·qHigh. One existing wide
product computes the full 128/512-bit a·b, and two more compute qLow·d and
qHigh·d. The reconstruction qLow·d +2ⁿ·qHigh·d+r has 192/768 checked bits.
Its low 128/512 bits must equal P and all upper 64/256 bits must be zero.
Checking only its low 128/512 bits would allow a false modular-overflow
witness; these components check the whole reconstruction.

The carry-save/ripple sum utility may discard carries only beyond its
statically requested width. No such carry is mathematically possible here:
for ADD, q·d+r≤(2ⁿ−1)²+(2ⁿ−1)<2²ⁿ; for MUL,
q·d+r≤(2²ⁿ−1)(2ⁿ−1)+(2ⁿ−1)<2³ⁿ. These bounds use the explicit limb widths,
even before r<d. The final subtraction r+NOT(d)+1 requires carry 0, hence r<d.

All product calls use the existing integer-wide hierarchy built from
32-bit partial products with Boolean carry equations. Carryless backend
field multiplication is not substituted for integer multiplication.

## Definition 4. Witness recipes

The 64-bit recipe uses u128 for the exact sum/product and division, splitting
a MUL quotient into low/high 64-bit words. The 256-bit ADD recipe makes a
five-limb sum. MUL uses checked u128 schoolbook accumulation into eight
limbs. Restoring division scans 257 or 512 numerator bits with a five-limb
remainder; the extra limb preserves the bit shifted above 256 before each
subtraction. Small moduli return all-zero advice.

The host recipe computes values only. Actual helper matrices, complete wide
product callees, reconstruction and the remainder bound determine acceptance.
Malicious coordinated quotient/remainder advice is checked independently of
the recipe. No quotient/remainder is accepted as a host authentication fact.

## Definition 5. Opcode transitions and data access

Both EVM bytes 08/09 charge 8 gas and require 3≤h≤1024. A completed visit replaces
stack slot h−3 by r and sets height h−2; the former top a and next b are
popped logically. The source control's gas32/height11 are computed canonical
words at the ports, with no redundant discarded-high-bit pins. Clocks and
PCs retain their existing 64-bit no-overflow guards. Paid memory is preserved.

Four normal components distinguish operation and 64/256-bit width. They
require m≥2, authenticate a/b/m and successor ROM, and bind the result hint
to the actual pure helper receipt. Narrow components receive a/b/m/r as
`[low64,0,0,0]`; full PUBLIC operand upper limbs cannot disappear merely by
choosing a narrow matrix. Unused private upper hints do not appear at ports.
The usual path has three operand history interactions and one fetch.

One pooled m∈{0,1} component covers both bytes. Its modulus receive is
`[oneBit,0,0,0]`, so exact stack matching enforces m∈{0,1}. It writes literal 0,
reads neither a nor b and calls no arithmetic helper. Their popped raw stack
histories stay unchanged. It authenticates the actual fetched successor and
uses its byte or shared fault 65536 as appropriate.

One pooled source-abort component accepts gas<8 or invalid height
(h<3 or h>1024). It has no operand, ROM or helper interactions, preserves
PC/height and enters shared fault with zero gas. Only the clock advances.

Two completed-next-undefined components execute the general full-word
operation, update its stack/timestamps and then emit 65536 with zero gas.
They cannot manufacture a source abort. A defined successor cannot use
these components; small moduli use their existing cheap pooled component.
No separate component is added for an undefined opcode byte.

All specialized bodies consume the SAME literal 08/09 byte. Pooled bodies
receive the canonical computed byte 8|oneBit. Normal outgoing dispatch is the
actual fetched byte; there is no private conformation tag/next-byte guess.

## Definition 6. Exact physical opcode interfaces

Normal and completed-next-fault bodies have 33 scalar inputs:

`[run,frame,code,clock,pc,gas,height,codeSize,ROM4,a4,b4,m4,rHint4,`
`aTS,bTS,mTS,codeTS,paidMemory]`.

The pure result hint is constrained by its actual call receipt. Narrow
bodies retain the same physical layout but discard unused private upper
operand/result fields at both stack and call ports.

The pooled small-modulus component has 20 inputs:

`[control8,ROM4,mHint4,mTS,codeTS,paidMemory,sourceByte]`.

The pooled source abort has 10:

`[control8,paidMemory,sourceByte]`.

The sourceByte input contributes only its low bit to literal 08/09; high
private bits are not dispatch labels. The normal helper receipt is 6 words
for 64-bit calls or 18 for 256-bit calls. Resource records remain 9-word memory
and 11-word execution control. The existing 52-word global native bound is
unchanged.

## Definition 7. Backend-review cost

The following are actual compiled Boolean matrices, not estimates of EVM
gas or unimplemented arithmetic predicates. Cryptographic/native rows are not used.

| Opcode component | Witness words | Boolean rows | Boolean terms |
| --- | ---: | ---: | ---: |
| `opcode_8_variant_1` | 52 | 1198 | 6692 |
| `opcode_8_variant_2` | 37 | 1006 | 5924 |
| `opcode_9_variant_1` | 52 | 1198 | 6692 |
| `opcode_9_variant_2` | 37 | 1006 | 5924 |
| `opcode_family_modular_small_modulus` | 31 | 899 | 5515 |
| `opcode_family_modular_source_abort` | 13 | 179 | 846 |
| `opcode_8_next_fault` | 52 | 1198 | 6693 |
| `opcode_9_next_fault` | 52 | 1198 | 6693 |

| Pure helper | Local rows/terms | Transitive rows/terms | Pure visits |
| --- | ---: | ---: | ---: |
| `integer_addmod64` | 639/3253 | 7,105/185,244 | 5 |
| `integer_addmod256` | 2367/12277 | 64,729/1,694,592 | 41 |
| `integer_mulmod64` | 703/3383 | 20,101/549,356 | 13 |
| `integer_mulmod256` | 2815/13559 | 189,901/5,060,504 | 121 |

The new twelve physical components contribute 14,406 local rows/77,451
terms. Runtime arithmetic cost must additionally count transitive callees:
ADDMOD calls one wide product; MULMOD calls three. The [recursive full product](Concrete-integers.md#integer-product) uses three
`integer_mul32` leaves for64 bits and27 leaves for256 bits, plus its
coordinators. Existing 32-bit products
dominate the totals. A normal opcode adds its own row/term cost and one
visit to the pure-helper total; fast/abort have no heavy callees.

These costs are large, especially general 256-bit MULMOD, and require
backend review before proof coupling or a claim of final efficiency. This
implementation supplies an executable finite library and witness recipes
for that review; it does not present the current Boolean multiplication
hierarchy as an optimized arithmetic accelerator. No new arithmetic oracle
is introduced to hide the cost.

## Definition 8. Executable evidence and remaining scope

Temporary actual recipes/matrices/call receipts match independent Python
integers on 28 helper cases across all four helpers. Cases include m∈{0,1},
all-ones inputs, 65/257-bit addition carry, full products, remainder carry,
and 64→256-bit crossings. Eighteen malicious advice cases reject, including
q−1 with r+m (right equality but wrong remainder range), incorrect
small-modulus quotients, prewrapped sums/products and coordinated MUL
quotients whose low 128/512 reconstructed bits look right while the high
64/256 bits are nonzero.

Twenty standalone opcode boundaries close across every physical body.
Fast/abort record no helper/advice visits. Seven malformed cases reject
locally or by actual permutation mismatch: invalid source selection,
normal-small modulus, false source abort, defined-byte fault, wide operands
on narrow ports, modulus 2 on the small path and a false result hint.
Discarded private narrow upper hints preserve identical canonical ports;
this is distinct from rejecting malformed PUBLIC stack data.

Twelve genuine code-driven PUSH→operation→STOP/shared-fault executions close
through actual stack declarations, 426 total visits with the recursive
product backend. They include both widths, m∈{0,1} with large unused a/b, actual low-gas source aborts and real
completed-next-undefined faults. Remainders are written before completed
fault, while source abort preserves operands. These start at a valid
code/control/resource boundary; they do not claim another full transaction
or state-root acceptance theorem. Formal refinements and EXP remain outside
this chunk.

Focused source exporter `ExportModularOpcodes.lean` emits the eight opcode
matrices. The Rust compiler appends the four modular helpers automatically after
the ten product/division definitions. Current integrated review artifacts are `/tmp/evm-parent-modular-opcode-workers.json`,
`evm-integrated-arithmetic-costs.csv`, `evm-parent-modular-helper-report.json`,
`evm-parent-modular-opcode-report.json`, `evm-parent-modular-opcode-frames.json`,
`evm-parent-modular-pipeline-report.json` and
`evm-parent-modular-pipeline-frames.json`. Runtime checks are temporary; no
source tests, example theorems or baseline Boolean proofs are added.
