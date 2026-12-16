# Bounded integer kernels

An integer kernel is an ordinary pure RCS component with explicit Boolean equations and an ordinary call receipt. Its operands use 64-bit limbs, low limb first. The backend's native binary-field multiplication is carryless and does not directly implement integer multiplication.

## Integer product

The [32-bit product kernel](../src/programs/evm/integers.rs) takes one word x + 2³²y with 0 ≤ x,y < 2³² and returns the exact 64-bit integer xy. It constrains every partial product and carry. Carry-save column reduction leaves two rows of bits; a final ripple addition produces the packed result.

The wider coordinators call this kernel on 32-bit digit pairs. The low-256-bit coordinator omits terms whose digit positions cannot affect its result. It uses 36 calls and returns xy mod 2²⁵⁶. The full coordinator uses 64 calls and returns the exact 512-bit product. A separate full 64-bit product uses four calls and returns two limbs.

The [MUL workers](../ZoltraakEVM/ZkEvm/Circuit/Integers.lean) have a general successful conformation and a successful conformation for two 64-bit operands. The latter checks both operands' high bits and the result's high 128 bits. Both charge five gas immediately and retain ordinary stack/code interactions. One pessimistic worker covers exceptional cases and an undefined next byte. Call receipts bind the expected result to the actual pure implementation; local equations in the calling frame alone do not establish that binding.

## Quotient and remainder

The division kernels take numerator n and divisor d and return (q,r). For d ≠ 0, their equations enforce qd + r = n and 0 ≤ r < d. For d = 0, they return (0,0), as required for the EVM's unsigned DIV and MOD results.

The relation forms D = d when d ≠ 0 and D = 1 otherwise, and N = n when d ≠ 0 and N = 0 otherwise. It then checks qD + r = N and r < D. Every bit of the double-width identity is checked. Since q,D,r each fit the operand width, qD + r is strictly below the double-width modulus; discarding overflow cannot create a false witness. D is always positive, so these equations determine q and r uniquely, including the zero-divisor case.

Quotient and remainder are supplied as witness advice and fully constrained by this relation and its product callee. The deterministic host recipe uses native division for 64 bits and a four-limb long-division loop for 256 bits. The component tool supplies this recipe. It is a witness computation, not an arithmetic acceptance oracle. [DIV/MOD/SDIV/SMOD components](Concrete-division-opcodes.md) now bind these actual receipts to gas, stack and instruction histories. Signed magnitude/restoration includes both minimum-integer/−1 cases. Zero divisors bypass the helper and the unused numerator read; genuine source faults also make no helper call. Division remains in the heavy-integer-multiplication group because its general Euclidean check calls a double-width product. ADDMOD/MULMOD and exponentiation remain open and in scope; wide product/division efficiency review continues.

## Execution cost

The counts below include all recursively called integer components, without an opcode worker's gas, stack or fetch plumbing.

| Kernel | Own Boolean rows | Product calls | Complete Boolean rows |
|---|---:|---|---:|
| 32×32 product | 2,016 | None | 2,016 |
| 64×64 full product | 159 | Four 32×32 products | 8,223 |
| 256×256 low product | 1,785 | Thirty-six 32×32 products | 74,361 |
| 256×256 full product | 3,807 | Sixty-four 32×32 products | 132,831 |
| 64-bit quotient/remainder | 448 | One full 64×64 product | 8,671 |
| 256-bit quotient/remainder | 1,792 | One full 256×256 product | 134,623 |

Status of the full-width integer paths: **probably needs improvement**.

These are explicit Boolean baseline implementations for efficiency review. The full-width paths are expensive. Small physical components do not make their repeated visits free. A backend integer extension or a better multiplication decomposition can replace these pure kernels without changing the opcode resource ports. Memory expansion uses its own much narrower products, described in the [efficiency review](Concrete-efficiency.md#memory-charge-width).

Refinement proofs are deferred until this implementation choice is reviewed. No new test/example theorem or cryptographic assumption is used to conceal the arithmetic work.
