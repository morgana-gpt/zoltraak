# Bounded integer kernels

An integer kernel is an ordinary pure RCS component with explicit Boolean equations and an ordinary call receipt. Its operands use64-bit limbs, low limb first. The backend's native binary-field multiplication is carryless and does not implement integer multiplication. A component is one definition; a visit executes that definition once. The costs below include all actual recursively called components.

## Integer product

The [32-bit full product](../src/programs/evm/integers.rs) receives one word x+2³²y, with x,y<2³², and returns exact64-bit xy. Partial products and carry equations constrain the result. Carry-save column reduction leaves two bit rows; a final ripple addition produces the packed answer. The truncated32-bit leaf omits partial products above bit31 and returns xy mod2³² with literal-zero high bits.

The [recursive product implementation](../src/programs/evm/integer_products.rs) supplies full64/128/256-bit and truncated64/128/256-bit products. For width w=2h, write x=x₀+2ʰx₁ and y=y₀+2ʰy₁. Compute p₀=x₀y₀, p₂=x₁y₁ and pδ=|x₁−x₀|·|y₁−y₀| using three full h-bit calls. The middle coefficient is c=p₀+p₂−(x₁−x₀)(y₁−y₀), and xy=p₀+2ʰc+2ʷp₂. Actual subtraction borrows determine both signs. Since c=x₀y₁+x₁y₀<2ʷ⁺¹, the intermediate arithmetic modulo2ʷ⁺¹ recovers c exactly. The assembled2w-bit product is exact.

A truncated w-bit product uses one full lower-half product and two truncated cross products: xy mod2ʷ = p₀+2ʰ((x₀y₁ mod2ʰ)+(x₁y₀ mod2ʰ)) mod2ʷ. The term2ʷx₁y₁ cannot affect the result. Every pure callee ID is constant; actual call receipts bind all returned product words. No product hint is accepted as an oracle.

The original six helper names, signatures and relative order remain intact. Four internal helpers follow: `integer_mul128_wide`, `integer_mul32_low`, `integer_mul64_low`, `integer_mul128_low`. Later services use the actual definition-vector length and named linking rather than assuming six registrations. Full64 is2→2 scalar words, full128 is4→4, full256 is8→8, and low256 is8→4. Packed32-bit leaves are1→1.

The [MUL components](../ZoltraakEVM/ZkEvm/Circuit/Integers.lean) retain general and64-bit-operand successful conformations and one shared pessimistic body. Both normal conformations charge five gas and keep the same stack/code ports. The [narrow body](Concrete-mul-narrow.md) structurally zero-extends both operands and the complete128-bit result at resource ports. It removes512 redundant pin rows while retaining the actual2→2 product receipt. A product backend change does not add resource-service visits or alter opcode dispatch.

## Quotient and remainder

The general division kernels receive n,d and return q,r. Define D=d,N=n when d≠0 and D=1,N=0 otherwise. The relation checks qD+r=N over all double-width bits and r<D. Structural widths bound qD+r below that modulus, so no discarded carry can hide an invalid witness. These equations uniquely determine Euclidean division, including q=r=0 for d=0.

Advice supplies q,r. Its deterministic CPU recipe uses native64-bit division or four-limb long division; it does not determine acceptance. Actual product calls and reconstruction equations check the advice. The recursive product backend reduces both existing general divrem helpers without changing their signatures. [DIV/MOD/SDIV/SMOD](Concrete-division-opcodes.md) use narrow helpers or four checked divisor buckets; the rare completed-next-fault body shares the general full-width helper. Bucket products remain rectangular32-bit leaf calls rather than recursive square products.

[ADDMOD/MULMOD](Concrete-modular-opcodes.md) use the full unwrapped sum/product, exact wide reconstruction and r<m. Their modulus0/1 conformation skips irrelevant operands and heavy helpers. [EXP](Concrete-exponentiation.md) uses these same fixed product helpers through its ranked private job; all149 declared ordinary opcode bytes now have bodies. Bigint-multiplication precompiles remain excluded.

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

Compared with the previous schoolbook decomposition, full256 falls from132831 to62362 rows, from3915864 to1682315 terms, from65 to40 visits and from2244 to1118 witness words. Its pure receipt payload falls from530 to402 scalar words, counting each call receipt once. Low256 falls from74361 to50181 rows, from2188232 to1394066 terms and from1260 to911 witness words, but visits rise37→40 and receipt payload302→382 words. This is a measured tradeoff, not a claim that every backend cost decreases.

Recursing to16-bit full-product leaves was also evaluated. It needed121 visits and1050 receipt words for full256, versus40 and402 with the retained32-bit leaf. The current implementation keeps the32-bit leaf. A direct schoolbook low64 alternative saved124 rows in the complete low256 tree but added420108 terms; the current composition favors the smaller matrix-term count. These comparisons concern actual finite implementations, not field-multiplication assumptions.

Status of the full-width paths: **probably needs improvement**. Integer extensions or further decomposition work can replace pure kernels while preserving opcode resource ports. Memory expansion uses much narrower dedicated products, described in the [efficiency review](Concrete-efficiency.md#memory-charge-width).

## Refinement targets and execution evidence

The deferred full-product theorem is: for w∈{32,64,128,256} and x,y<2ʷ, a closed owned call returns the2w-bit encoding of xy. The truncated theorem returns xy mod2ʷ. The divrem theorem returns the unique pair specified above. Composition must preserve these contracts through every constant-target receipt and account for the complete visit bounds. These are proof targets; this change adds no refinement proof or example theorem.

Temporary executions of all eight canonical registered product definitions match independent Python integer arithmetic on272 cases, including zero, maximal factors, opposing/equal half differences, carries and random factors. Their3944 actual visits satisfy local matrices and complete receipt balance. The integrated modular helpers accept28 cases and reject18 coordinated advice attacks; opcode windows accept20 and reject7 malformed cases; twelve code-driven modular programs close with426 visits. Division/bucket replays cover116 accepted opcode/program cases and48 rejections, plus108 accepted helper calls and12 malformed-advice rejections. The complete literal bytecode/storage message still closes its public/root/resource boundary with285 visits. No source tests or baseline Boolean proofs are introduced. Exporter/backend refinement remains deferred until efficiency review.
