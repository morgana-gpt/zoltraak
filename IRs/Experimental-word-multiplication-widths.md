# Integer multiplication widths in the EVM program

The initial scalar multiplication engine can use 21-bit operands for the sites below, with explicit padding/range checks and a decomposition of memory's 22-bit sum. The existing 32-bit helper ABI is not a reason to make every scalar multiplication 32×32. Full integer products remain with the distinguished BigMul family.

## Actual scalar sites

| Site | Mathematical operands | Result information needed |
| --- | --- | --- |
| General memory-growth cost, current formula | d = n−o has 21 bits; n+o has 22 bits | Current source declares 43 bits; the correlated exact product is n²−o². |
| General memory-growth cost, midpoint formula | d has 21 bits; m = floor((n+o)/2) has 21 bits | Recover d(n+o) = 2dm + e d, where e = (n+o) mod 2. The e d term is a canonical-bit select. |
| Memory square remainder | Low nine bits of old extent, squared | Only the low nine result bits, modulo 512. |
| EXP power-of-two direct case | Eight-bit base logarithm × eight-bit exponent | Full 16-bit product; high eight bits determine saturation. |
| LOG0–LOG4 topic charge | topics+1 ≤ 5, times constant 375 | At most 1,875, hence 11 result bits; current expression declares 12. Constant multiplication can use bounded additions. |
| MODEXP price: words squared | w ≤ 128, stored in eight bits | w² ≤ 16,384, hence 15 bits. |
| MODEXP price: cross coefficient | w ≤ 128 times (complexity+iterations) ≤ 48,895 | At most 6,258,560, hence 23 bits. The second factor fits 16 bits. |
| MODEXP price: raw price | complexity ≤ 32,768, stored in 16 bits; iterations ≤ 16,127, stored in 14 bits | At most 528,449,536, hence 29 bits. |

The memory formula is defined in [Memory.lean](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/Memory.lean#L50-L103). The EXP product is explicit in [Exponentiation.lean](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/Exponentiation.lean#L90-L97). The LOG expression and topic bound are in [LogOpcodes.lean](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/LogOpcodes.lean#L24-L30) and its [guard](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/LogOpcodes.lean#L87-L95).

The MODEXP quote currently packs w, complexity and iterations into a single distinguished 256×256 product: multiplying w + complexity·2¹²⁸ by w + iterations·2¹²⁸ produces the square, cross coefficient and raw price in separate digit positions. Its [bounded inputs/results](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/ModexpPrecompile.lean#L122-L179) and [product receipt](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/ModexpPrecompile.lean#L183-L192) expose the three scalar products above. The exceptional quote also computes them, so the operand guards cannot be discarded on its failure path.

## Gas ceiling and memory bounds

Let C(w) = 3w + floor(w²/512), as in the [EVM memory semantics](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/EVM/Steps.lean#L31-L39). Under the explicit hypotheses C(w) ≤ gas < 2³², the greatest possible w is 1,482,142:

- C(1,482,142) = 4,294,963,824.
- C(1,482,143) = 4,294,969,617 > 2³²−1.
- Such a funded extent fits 21 bits and its square fits 41 bits.

The proposed Lean lemmas `affordable_extent`, `affordable_square` and `candidate_square` in the new experimental memory-width module prove these conditional bounds. The [checked module](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/ZoltraakEVM/ZkEvm/Experimental/MemoryWidth.lean#L16-L58) is published on the experimental branch. The whole-EVM invariant connecting paid memory to frame-initial gas remains a separate obligation; the numeric ceiling does not prove that invariant by itself.

Two individually funded extents can still have a 22-bit sum. Therefore the current difference-product formula cannot simply reinterpret n+o as a 21-bit operand. The midpoint identity avoids that problem with one 21×21 integer multiply, a shift, a canonical-bit select and addition. The new `midpoint_bound` and `product_through_midpoint` lemmas prove the required narrowing and identity without assuming affordability or ordered extents.

An unaffordable candidate extent can use all 21 bits. Its square may need 42 bits, so the stronger 41-bit funded bound must not be applied before gas classification. Oversized requested geometry is checked before treating its truncated extent as a successful expansion. Empty ranges continue to allow arbitrary original 256-bit offsets.

## Retained integer-helper ABIs

The [current native helper table](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/src/programs/evm/integers.rs#L228-L243) retains these source interfaces:

| Helper | Input width | Output width |
| --- | --- | --- |
| integer_mul32 | Two packed 32-bit operands | Full 64 bits |
| integer_mul32_low | Two packed 32-bit operands | Low 32 bits |
| integer_mul64_wide / integer_mul64_low | 64×64 | Full 128 / low 64 bits |
| integer_mul128_wide / integer_mul128_low | 128×128 | Full 256 / low 128 bits |
| integer_mul256_wide / integer_mul256_low | 256×256 | Full 512 / low 256 bits |

The [wrappers](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/src/programs/evm/native_products.rs#L6-L41) zero-pad these operands into the distinguished full 256×256 relation and select the required result prefix. The 64/128-bit paths support narrow MUL/EXP cases and quotient/remainder reconstruction. They are wider integer arithmetic, not evidence that scalar bookkeeping needs a 32-bit initial chiplet. The legacy Boolean/Karatsuba factories also retain 32-bit leaves; the current native linker selects the wrappers instead.
