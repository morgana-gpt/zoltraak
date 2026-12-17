# Bounded integer kernels

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

**Backend status:** The active EVM linker now uses the
[distinguished full product and width wrappers](Concrete-mul256-native.md#definition-4-scalar-arithmetic-linking).
The recursive Boolean product construction and cost comparisons below describe
the earlier backend. Their integer contracts remain useful; current helper costs
and native-product counts are in that native-backend reference and the
[physical catalogue](Concrete-components.csv).

An integer kernel is an ordinary pure RCS component with explicit Boolean equations and an ordinary call receipt. Its operands use 64-bit limbs, low limb first. The backend's native binary-field multiplication is carryless and does not implement integer multiplication. A component is one definition; a visit executes that definition once. The costs below include all actual recursively called components.

## Integer product

The [32-bit full product](../src/programs/evm/integers.rs) receives one word x+2³²y, with x,y<2³², and returns exact 64-bit xy. Partial products and carry equations constrain the result. Carry-save column reduction leaves two bit rows; a final ripple addition produces the packed answer. The truncated 32-bit leaf omits partial products above bit 31 and returns xy mod 2³² with literal-zero high bits.

The [recursive product implementation](../src/programs/evm/integer_products.rs) supplies full 64/128/256-bit and truncated 64/128/256-bit products. For width w=2h, write x=x₀+2ʰx₁ and y=y₀+2ʰy₁. Compute p₀=x₀y₀, p₂=x₁y₁ and pδ=|x₁−x₀|·|y₁−y₀| using three full h-bit calls. The middle coefficient is c=p₀+p₂−(x₁−x₀)(y₁−y₀), and xy=p₀+2ʰc+2ʷp₂. Actual subtraction borrows determine both signs. Since c=x₀y₁+x₁y₀<2ʷ⁺¹, the intermediate arithmetic modulo 2ʷ⁺¹ recovers c exactly. The assembled 2w-bit product is exact.

A truncated w-bit product uses one full lower-half product and two truncated cross products: xy mod 2ʷ = p₀+2ʰ((x₀y₁ mod 2ʰ)+(x₁y₀ mod 2ʰ)) mod 2ʷ. The term 2ʷx₁y₁ cannot affect the result. Every pure callee ID is constant; actual call receipts bind all returned product words. No product hint is accepted as an oracle.

The original six helper names, signatures and relative order remain intact. Four internal helpers follow: `integer_mul128_wide`, `integer_mul32_low`, `integer_mul64_low`, `integer_mul128_low`. Later services use the actual definition-vector length and named linking rather than assuming six registrations. Full 64 is 2→2 scalar words, full 128 is 4→4, full 256 is 8→8, and low 256 is 8→4. Packed 32-bit leaves are 1→1.

The [MUL components](../ZoltraakEVM/ZkEvm/Circuit/Integers.lean) retain general and 64-bit-operand successful conformations and one shared pessimistic body. Both successful conformations charge five gas and keep the same stack/code ports. The [narrow body](Concrete-mul-narrow.md) structurally zero-extends both operands and the complete 128-bit result at resource ports. It removes 512 redundant pin rows while retaining the actual 2→2 product receipt. A product backend change does not add resource-service visits or alter opcode dispatch.

## Quotient and remainder

The general division kernels receive n,d and return q,r. Define D=d,N=n when d≠0 and D=1,N=0 otherwise. The relation checks qD+r=N over all double-width bits and r<D. Structural widths bound qD+r below that modulus, so no discarded carry can hide an invalid witness. These equations uniquely determine Euclidean division, including q=r=0 for d=0.

Advice supplies q,r. Its deterministic CPU recipe uses native 64-bit division or four-limb long division; it does not determine acceptance. Actual product calls and reconstruction equations check the advice. The recursive product backend reduces both existing general divrem helpers without changing their signatures. [DIV/MOD/SDIV/SMOD](Concrete-division-opcodes.md) use narrow helpers or four checked divisor buckets; the rare completed-next-fault body shares the general full-width helper. Bucket products remain rectangular 32-bit leaf calls rather than recursive square products.

[ADDMOD/MULMOD](Concrete-modular-opcodes.md) use the full unwrapped sum/product, exact wide reconstruction and r<m. Their modulus 0/1 conformation skips irrelevant operands and heavy helpers. [EXP](Concrete-exponentiation.md) uses these same fixed product helpers through its ranked private job; all 149 declared ordinary opcode bytes now have bodies. Bigint-multiplication precompiles remain excluded.

## Execution cost

These measured totals exclude opcode gas, stack and fetch plumbing. Complete terms include constants; witness words sum across all actual visits.

| Kernel | Own Boolean rows | Complete Boolean rows | Complete terms | Complete visits | Complete witness words |
|---|---:|---:|---:|---:|---:|
|32×32 full|2016|2016|59188|1|33|
|64×64 full|418|6466|181991|4|111|
|128×128 full|834|20232|554848|13|357|
|256×256 full|1666|62362|1682315|40|1118|
|32×32 low|1024|1024|29101|1|17|
|64×64 low|63|4127|117858|4|73|
|128×128 low|127|14847|418655|13|267|
|256×256 low|255|50181|1394066|40|911|
|64-bit quotient/remainder|448|6914|184162|5|122|
|256-bit general quotient/remainder|1792|64154|1691014|41|1162|

Compared with the previous schoolbook decomposition, full 256 falls from 132831 to 62362 rows, from 3915864 to 1682315 terms, from 65 to 40 visits and from 2244 to 1118 witness words. Its pure receipt payload falls from 530 to 402 scalar words, counting each call receipt once. Low 256 falls from 74361 to 50181 rows, from 2188232 to 1394066 terms and from 1260 to 911 witness words, but visits rise 37→40 and receipt payload 302→382 words. This is a measured tradeoff, not a claim that every backend cost decreases.

Recursing to 16-bit full-product leaves was also evaluated. It needed 121 visits and 1050 receipt words for full 256, versus 40 and 402 with the retained 32-bit leaf. The current implementation keeps the 32-bit leaf. A direct schoolbook low 64 alternative saved 124 rows in the complete low 256 tree but added 420108 terms; the current composition favors the smaller matrix-term count. These comparisons concern actual finite implementations, not field-multiplication assumptions.

Status of the full-width paths: **probably needs improvement**. Integer extensions or further decomposition work can replace pure kernels while preserving opcode resource ports. Memory expansion uses much narrower dedicated products, described in the [efficiency review](Concrete-efficiency.md#memory-charge-width).

## Refinement targets and execution evidence

The deferred full-product theorem is: for w∈{32,64,128,256} and x,y<2ʷ, a closed owned call returns the 2w-bit encoding of xy. The truncated theorem returns xy mod 2ʷ. The divrem theorem returns the unique pair specified above. Composition must preserve these contracts through every constant-target receipt and account for the complete visit bounds. These are proof targets; this change adds no refinement proof or example theorem.

The kernels and witness recipes are implemented and used by the opcode library.
The [implementation audit](Concrete-library-audit.md) records the completed
library milestone, while the [opcode source index](Concrete.md#opcode-implementation-sources)
links their Lean callers and Rust DSL bodies. Executing the matrices and closing
call receipts provides implementation evidence; the general refinement targets
above remain deferred until efficiency review.
