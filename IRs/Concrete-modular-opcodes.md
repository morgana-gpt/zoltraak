# Concrete ADDMOD and MULMOD

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

**Backend update:** Products now use the
[native full-product implementation](Concrete-mul256-native.md#definition-4-scalar-arithmetic-linking).
Its complete helper costs supersede the earlier Boolean-product comparisons.
The arithmetic equations and opcode interfaces below remain the contract;
the [catalogue](Concrete-costs.csv) gives current local opcode costs.

## Definition 1. Abstraction and result

These are finite pure integer components and concrete EVM opcode components
with ordinary resource ports. They continue the concrete matrix/recipe
library below deterministic EVM semantics. Full integer products are supplied
by the shared native relation, with explicit call receipts.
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
| `helper_ADDMOD_0x08_integer_64` | `[a, b, m]` | `[r]` | `[q, r]`, 2 words |
| `helper_ADDMOD_0x08_integer_256` | `[a4, b4, m4]` | `[r4]` | `[q4, r4]`, 8 words |
| `helper_MULMOD_0x09_integer_64` | `[a, b, m]` | `[r]` | `[qLow, qHigh, r]`, 3 words |
| `helper_MULMOD_0x09_integer_256` | `[a4, b4, m4]` | `[r4]` | `[q8, r4]`, 12 words |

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
popped logically. The source control's 32-bit gas/11-bit stack height are computed canonical
words at the ports, with no redundant discarded-high-bit pins. Clocks and
PCs retain their existing 64-bit no-overflow guards. Paid memory is preserved.

Four successful components distinguish operation and 64/256-bit width. They
require m≥2, authenticate a/b/m and successor ROM, and bind the result hint
to the actual pure helper receipt. Narrow components receive a/b/m/r as
`[low64, 0, 0, 0]`; full PUBLIC operand upper limbs cannot disappear merely by
choosing a narrow matrix. Unused private upper hints do not appear at ports.
The usual path has three operand history interactions and one fetch.

One pooled m∈{0,1} component covers both bytes. Its modulus receive is
`[oneBit, 0, 0, 0]`, so exact stack matching enforces m∈{0,1}. It writes literal 0,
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

`[run, frame, code, clock, pc, gas, height, codeSize, ROM4, a4, b4, m4, rHint4,`
`aTS,bTS,mTS,codeTS,paidMemory]`.

The pure result hint is constrained by its actual call receipt. Narrow
bodies retain the same physical layout but discard unused private upper
operand/result fields at both stack and call ports.

The pooled small-modulus component has 20 inputs:

`[control8, ROM4, mHint4, mTS, codeTS, paidMemory, sourceByte]`.

The pooled source abort has 10:

`[control8, paidMemory, sourceByte]`.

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
| `opcode_ADDMOD_0x08_variant_1` | 52 | 1198 | 6692 |
| `opcode_ADDMOD_0x08_variant_2` | 37 | 1006 | 5924 |
| `opcode_MULMOD_0x09_variant_1` | 52 | 1198 | 6692 |
| `opcode_MULMOD_0x09_variant_2` | 37 | 1006 | 5924 |
| `opcode_family_ADDMOD_0x08__MULMOD_0x09_small_modulus` | 31 | 899 | 5515 |
| `opcode_family_ADDMOD_0x08__MULMOD_0x09_source_abort` | 13 | 179 | 846 |
| `opcode_ADDMOD_0x08_next_fault` | 52 | 1198 | 6693 |
| `opcode_MULMOD_0x09_next_fault` | 52 | 1198 | 6693 |

| Pure helper | Local rows/terms | Transitive rows/terms | Pure visits |
| --- | ---: | ---: | ---: |
| `helper_ADDMOD_0x08_integer_64` | 639/3253 | 7,105/185,244 | 5 |
| `helper_ADDMOD_0x08_integer_256` | 2367/12277 | 64,729/1,694,592 | 41 |
| `helper_MULMOD_0x09_integer_64` | 703/3383 | 20,101/549,356 | 13 |
| `helper_MULMOD_0x09_integer_256` | 2815/13559 | 189,901/5,060,504 | 121 |

The new twelve physical components contribute 14,406 local rows/77,451
terms. Runtime arithmetic cost must additionally count transitive callees:
ADDMOD calls one wide product; MULMOD calls three. The [recursive full product](Concrete-integers.md#integer-product) uses three
`integer_mul32` leaves for 64 bits and 27 leaves for 256 bits, plus its
coordinators. Existing 32-bit products
dominate the totals. A normal opcode adds its own row/term cost and one
visit to the pure-helper total; fast/abort have no heavy callees.

These costs are large, especially general 256-bit MULMOD, and require
backend review before proof coupling or a claim of final efficiency. This
implementation supplies an executable finite library and witness recipes
for that review; it does not present the current Boolean multiplication
hierarchy as an optimized arithmetic accelerator. No new arithmetic oracle
is introduced to hide the cost.

## Definition 8. Refinement boundary

The intended helper theorem states that balanced pure calls return the exact
unwrapped ADDMOD/MULMOD result from
[Definition 1](#definition-1-abstraction-and-result). It must account for modulus
0/1 normalization, the full reconstruction width and the strict remainder bound.
The intended opcode theorem additionally relates valid control and stack/code
histories to the stated gas, stack, resource and dispatch effects.

The opcode bodies, four pure helpers and their witness recipes are implemented.
The [source index](Concrete.md#opcode-implementation-sources) links the Lean
constructors and Rust DSL definitions. Their general refinements remain deferred
until efficiency review. [EXP](Concrete-exponentiation.md) is also implemented
and uses the same product hierarchy; bigint-multiplication precompiles remain
outside the profile.
