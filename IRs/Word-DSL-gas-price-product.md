# Complete gas × price integer product

The pure callable `gas_price_product(gas, price_0, price_1, price_2, price_3)` returns five little-endian 64-bit limbs of the complete ordinary integer product. Gas is explicitly constrained to 32 bits; all 256 price bits are accepted. The result is below 2²⁸⁸, and the fifth limb is retained even when it is nonzero. This helper does not purchase gas, compare balances, authenticate an account or mutate state. [Input contract](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/ZoltraakEVM/ZkEvm/WordDsl/GasPriceProduct.lean#L15-L19), [output and bound constraints](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/ZoltraakEVM/ZkEvm/WordDsl/GasPriceProduct.lean#L111-L121).

## Integer decomposition and carry recurrence

Let B = 2²¹. The price is p₀ + p₁B + … + p₁₂B¹², with twelve 21-bit digits and a final four-bit digit. Gas is g₀ + g₁B, with 21-bit and 11-bit digits. Price digits 3, 6 and 9 cross physical 64-bit input limbs; each is assembled from two constrained slices. Gas's range assertion excludes high bits that would otherwise disappear from its two slices. [Complete decomposition and all 26 products](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/ZoltraakEVM/ZkEvm/WordDsl/GasPriceProduct.lean#L21-L56).

| Product class | Count | Operand widths | Complete product width |
| --- | ---: | --- | ---: |
| p₀…p₁₁ times g₀ | 12 | 21 × 21 | 42 bits |
| p₁₂ times g₀ | 1 | 4 × 21 | 25 bits |
| p₀…p₁₁ times g₁ | 12 | 21 × 11 | 32 bits |
| p₁₂ times g₁ | 1 | 4 × 11 | 15 bits |

All use the existing fixed Narrow21 family. For column k, add its one or two contributing products and the preceding carry using checked Add64 operations. The low 21 bits form result digit dₖ. Every one of the remaining 43 word bits is retained as the next carry, rather than trusting a narrower annotation. The last column is retained in full and explicitly constrained to 15 bits. [Column construction](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/ZoltraakEVM/ZkEvm/WordDsl/GasPriceProduct.lean#L57-L86).

| Column | Bound on complete sum | Carry bound |
| --- | --- | --- |
| 0 | (B − 1)² < 2⁴² | B − 2 |
| 1…11 | B² + 2046B − 1 < 2⁴³ | B + 2045 |
| 12 | 2063B − 17 < 2³³ | 2062 |
| 13 | 15·2047 + 2062 = 32767 < 2¹⁵ | Zero beyond this column |

These bounds follow from the actual sliced operand widths and the preceding complete carry. They are explanatory derivations, not trusted witness metadata. Checked word additions and exact slice constraints enforce the recurrence. No column can approach 64-bit overflow. The final 15-bit assertion excludes a phantom high carry and accounts for the complete 288-bit result.

## Five-word assembly and size

The radix digits crossing output-word boundaries are d₃, d₆, d₉ and d₁₂. Split off respectively 1, 2, 3 and 4 low bits. The low fragments fill the end of the preceding 64-bit output, and the high fragments begin the following output. The last output is `(d₁₂ >> 4) XOR (d₁₃ << 17)` and has at most 32 bits. Every shifted fragment has constrained support ending at bit 63 or earlier. Its public F64 coefficient multiplication therefore performs the intended ordinary shift without reduction; disjoint bit supports make XOR equal integer concatenation. [Boundary splits and affine assembly](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/ZoltraakEVM/ZkEvm/WordDsl/GasPriceProduct.lean#L87-L110).

| Source materialization | Words |
| --- | ---: |
| Input gas plus four price limbs | 5 |
| Input slices | 18 |
| Narrow21 results | 26 |
| Checked addition results | 25 |
| Column digit/carry slices | 26 |
| Output-boundary slices | 8 |
| Total physical/named primary words | 108 |

The five outputs are affine views and allocate no extra source registers. There are no unnamed compiler auxiliaries in this body. The compiled arithmetic image contains 26 Narrow21 calls, 25 AddCarry64 calls and 54 And64 calls: 52 slices plus the gas/final-column range assertions. At arities 3, 5 and 3, these give 365 image words per visit. These counts are checked by the actual compiler in the replay. [Layout/image assertions and raw-frame capture](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/benchmarks/word-chiplets/rlp-header-replay/gas-product-replay.rs#L23-L44).

## Executable validation and remaining boundary

The isolated export has 43 bodies, with all 42 earlier header-source records exactly unchanged. One complete 166,576-byte proof accepts 362 independent ordinary-integer oracle cases: each of the 256 price bits, each of the 32 gas bits, all-zero/maximal operands, cross-word and high-fifth-limb products, 64 deterministic random cases, and the original RSP transaction's parsed gas/price values. The latter pair is a pure public-input test here, not a newly composed header/admission proof.

Eight generated false proofs reject. They cover gas bits beyond bit 31; deletion of a nonzero fifth limb; altered low and high retained output limbs with every local relation still valid; and altered final-column, carry and cross-input-limb product witnesses. The exact from-Git replay rebuilds all 18 Lean modules, validates the frozen runtime hashes and previous export, and reproduces the source export, fixture, raw physical frames, public boundary, proof and report byte-for-byte. Generated proof/witness data remain outside Git. [Integer oracle fixture generator](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/benchmarks/word-chiplets/rlp-header-replay/make-gas-product-fixtures.py#L13-L44), [complete proof/rejection driver](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/benchmarks/word-chiplets/rlp-header-replay/gas-product-replay.rs#L45-L70).

A later affordability consumer must compare the complete five-limb G·feeCap product against the sender balance extended by a zero high limb. A later purchase consumer can use the same helper for G·effectivePrice. Neither may truncate the fifth product limb before checking eligibility. Actual sender/state binding, prepayment, transaction authority, signature validation and settlement remain separate work. No new chiplet, channel, source-schema operation or fast conformation is introduced.
