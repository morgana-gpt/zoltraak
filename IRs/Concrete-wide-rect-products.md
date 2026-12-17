# Rectangular products for initial base reduction

## Integers and purpose

Let B = 2²⁵⁶. Operand A has q digits, operand M has m digits, and their full product has q + m digits, with 1 ≤ q,m ≤ 32. Digits are namespace 0 RAM words with four low-first 64-bit limbs; digit index 0 is least significant. The family computes the exact product A·M, including all high digits and carries. It does not approximate multiplication with carryless field products.

This is useful for MODEXP's initial base reduction. If X has b significant radix-B digits and M has m significant digits, then b < m implies X < M. Otherwise M ≥ Bᵐ⁻¹ and X < Bᵇ imply floor(X/M) < Bᵇ⁻ᵐ⁺¹. Thus the quotient needs q = b − m + 1 digits. The actual operand-preparation phase must establish those significant lengths; the product family itself accepts any bounded digit arrays, including leading zeros.

The initial reduction therefore needs q·m native full products rather than padding both inputs to max(b,m). For b = m = 32 the quotient has one digit and only 32 native products are needed. For b = 32 and m = 1, q = 32 and the count is also 32. Both replace 1,024 native products in the padded construction. Once reduced, ordinary repeated squaring uses the existing equal-width product path at the modulus width.

A component is a fixed matrix and its ports. This family has four components. A visit is one execution of a component. This document specifies a reusable arithmetic subprogram; funded MODEXP admission, operand preparation, advice writes, exponentiation and final native halt are still separate work.

## Owned banks and protocol

Inputs and output use three distinct banks of one private native frame. Each bank has 64 namespace 0 words at indices 64·bank through 64·bank + 63. Bank IDs are in 0…7; frame/run identifiers and clocks retain all 64 bits. A declaration bound of 512 words is sufficient. Input values remain stable for the entire invocation; output ownership is exclusive. Source timestamps precede each access, and every visit that reads or writes RAM advances the current clock once without wrap.

Flag 129 is the nine-word request:

`[129, run, frame, startClock, q, m, bankA, bankM, bankProduct]`.

Flag 130 is the existing-sized 14-word hot cursor:

`[130, run, frame, startClock, currentClock, accumulatorLow4, accumulatorMiddle4, packed]`.

The packed word contains six high accumulator bits at bits 0–5; six-bit q, m, column, term and end counters at bits 6, 12, 18, 24 and 30; then three three-bit bank IDs at bits 36, 39 and 42. Bits 45–63 are zero. Every receive reconstructs this canonical word. Neither clocks nor identifiers are narrowed.

Flag 131 is the ten-word completion:

`[131, run, frame, startClock, q, m, bankA, bankM, bankProduct, endClock]`.

All source counts and bank identities are retained. The completion cannot be attached to another shape or pair of operands by reusing a ticket. The caller still owns the private banks and the single invocation clock domain.

## Column construction and termination

For a column c, the term component multiplies Aᵢ by M꜀₋ᵢ for max(0,c − m + 1) ≤ i ≤ min(c,q − 1). Its one fixed named pure callee is `integer_mul256_wide`, with all eight result limbs bound to the actual 18-word receipt. Each native execution is generated once and reused at precisely that call; the target, arguments and output arity must match.

The accumulator retains 518 bits. Every term uses full integer addition with an explicit rejected 519th-bit carry. There are at most 32 products in a column, and the previous carry is bounded by the same full-product construction. No product limb is discarded. The term component also checks both actual source indices against their respective operand lengths.

A column can retire only after the term counter reaches end + 1. It writes the complete low digit and shifts the remaining carry down by 256 bits. The final column is q + m − 1; it contains no new term. Its receive port requires all remaining high carry to be zero, writes the last digit and emits completion 131. Even when q + m = 64 the last index is 63, so six-bit counters suffice.

The finite rank first decreases the remaining terms of a column, then advances the column strictly toward q + m − 1. Only the qualified begin establishes the initial counts, indices and zero accumulator. Detached cyclic cursors cannot replace a finite begin-to-completion execution.

## Physical inputs and witness API

`wide_rect_begin` has eight inputs: run, frame, start clock, q, m and three bank IDs.

`wide_rect_term` has 31 inputs: the 13-word cursor payload, four A digit limbs, four M digit limbs, their prior timestamps, then eight native product result hints. These hints are constrained by the actual named call receipt.

`wide_rect_column` and `wide_rect_finish` each have 18 inputs: cursor payload 13, the old product word's four limbs and its prior timestamp.

`wide_rect_products::execute` accepts `RectProductJob {run, frame, clock, digits_a, digits_b, bank_a, bank_b, bank_out, memory}`. It returns the existing `ProductExecution` and report structure. The coordinator follows actual emitted cursors, validates local matrices and checks complete padded balance against the request, completion and actual touched RAM endpoints. Output values are established by those matrices and native receipts, not a host product oracle.

The companion `wide_remainder::execute_rectangular` consumes the actual product internally and certifies N = A·M + R with R < M. It uses one new begin and the existing five shared scan components. The scan reads m remainder/modulus digits and q + m numerator/product digits. Its qualified completion 133 includes both q and m. No speculative high-zero assumption or padding to max(q,m) is required.

The existing 123/125 and 126/128 interfaces retain their fields and semantics. The shared certifier's internal packed word adds the final index and a mode bit; ordinary-mode completion's extra physical word is forced to zero and therefore equals the former tuple under existing bus padding. Its public report remains 11 words.

## Measured program cost

| Rectangular component | Boolean rows | Boolean terms | Witness words |
| --- | ---: | ---: | ---: |
| begin | 89 | 473 | 10 |
| term | 743 | 4,398 | 43 |
| column | 193 | 1,125 | 21 |
| finish | 154 | 784 | 17 |
| Total static family | 1,179 | 6,780 | — |

The full product uses q·m native products, 2q·m + q + m + 1 visits, and 743q·m + 193(q + m) + 50 Boolean rows.

The rectangular certificate adds q + m + 1 visits and at least 847m + 212q + 55 rows. An incrementing nonfinal upper digit adds 255 rows; an incrementing final digit adds 256. The combined minimum is 743q·m + 405q + 1,040m + 105 rows, with 2q·m + 2(q + m) + 2 visits. At (q,m) = (1,32) this is 57,566 rows and 132 visits; at (32,1) it is 37,881 rows and 132 visits, both with 32 native products. These are program costs rather than prover timings.

The additional rectangular certifier begin costs 51 rows / 230 terms. With the shared scan's limit/mode update, the seven-component certificate family totals 2,294 rows / 13,107 terms. No scan body is duplicated. The new family's largest tuple is 18 words, preserving the catalogue's 52-word maximum.

## Execution evidence and scope

Focused actual executions include both extreme asymmetric widths, equal widths through 32 × 32, uneven widths, zero product factors, leading-zero modulus digits, modulus 1, carry propagation, and full 64-bit identifiers/clocks. They close the native receipts, column cursors, shared scan cursors and RAM endpoints. Negative cases mutate q/m/mode/start identities, numerator/modulus/remainder values, the remainder bound, high product digits, native result hints, final carry and early column retirement. Zero/oversized lengths, bank aliases and clock overflow are rejected.

Two further traces use actual immutable-source copies, rectangular products and certificates, followed by real scratch declarations and anchors with independently computed final values. All private RAM histories close after the certificate. Their external boundary still contains the owned arithmetic/copy requests, immutable-source histories and declaration demand. These subprogram traces do not claim funded MODEXP or whole-message completion.

Existing full-product and equal-width certificate execution suites are replayed with the new shared cursor metadata, including actual declaration closure. No proof generation, source test, new multiplier backend or semantic acceptance predicate is introduced.
