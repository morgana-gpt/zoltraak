# Full-width quotient and remainder certification

## Integer representation and contract

Let B = 2²⁵⁶. An n-digit integer is Σᵢ xᵢBⁱ, where every digit xᵢ is an EVM word and 1 ≤ n ≤ 32. Each RAM digit has four 64-bit limbs in low-limb-first order. The numerator N and intermediate product P use 2n digits; the quotient Q, modulus M and remainder R use n digits.

This family certifies N = Q·M + R and 0 ≤ R < M. In particular, acceptance implies M > 0. It implements neither a zero-modulus convention nor an exponentiation algorithm. A MODEXP driver must select its zero-modulus behavior separately and must populate Q and R as untrusted witness values before requesting certification.

A component is one fixed matrix with its message ports. A visit is one execution of a component. This family contains seven components, including one rectangular begin that shares the five scan components. It makes no native multiplication call: it consumes one actual, fully qualified completion of the existing full product family.

## Bank ownership and lifetime

The eight private banks occupy namespace 0 RAM of one native frame. Bank b contains word indices 64b through 64b + 63. Every bank ID is in 0…7. A declaration bound of 512 words covers every allowed bank; a caller may instead declare a smaller adequate bound for its actual indices. These are private workspace declarations, not EVM paid-memory expansion.

The numerator, product, remainder and modulus banks must be pairwise distinct. The quotient bank may equal the numerator, remainder or modulus bank, provided the actual stored values satisfy both uses. The product bank must differ from the quotient and modulus banks, as already checked by the product family. A shared quotient/modulus bank uses the product family's square path.

The caller owns these banks from the product request until certification completes. Q and M remain stable while the product is computed. P remains stable after the product finishes; M, R and N remain stable through the certificate scan. No other component may write into these owned histories or introduce backdated accesses during that interval. The supplied coordinator enforces this composition by extending the same actual RAM endpoints, with no intervening writes. General callers must provide the same ownership and chronology condition.

Run identifiers, frame identifiers and clocks retain all 64 bits. The product start clock identifies the particular product invocation. The certifier starts at that product's actual end clock, not a guessed end clock, and every subsequent scan visit advances the clock once without wrap.

## Request, cursor and completion

Flag 126 is the request:

`[126, run, frame, productStartClock, n, Nbank, Qbank, Mbank, Rbank, Pbank]`.

The begin component also consumes the genuine product completion:

`[125, run, frame, productStartClock, n, Qbank, Mbank, Pbank, productEndClock]`.

Every field is matched. There is one linear completion, consumed once; the certifier cannot substitute a privately claimed product. The request deliberately has no separate guessed product end clock.

Flag 127 is the six-word scan cursor:

`[127, run, frame, productStartClock, currentClock, packed]`.

The packed word contains an addition carry at bit 0, a comparison carry at bit 1, six-bit n at bits 2–7, a six-bit digit index at bits 8–13, and the five three-bit bank IDs N/Q/M/R/P at bits 14–28. Bits 29–34 contain the last numerator/product digit index and bit 35 selects the rectangular protocol. Bits 36–63 are zero. The ordinary begin seeds lastIndex = 2n − 1 and mode = 0; the rectangular begin seeds lastIndex = q + m − 1 and mode = 1. Neither field is free advice. Receive ports reconstruct this canonical word, so discarded upper private input bits cannot change an externally supplied cursor. No identifier or clock is narrowed.

Flag 128 is the completion:

`[128, run, frame, productStartClock, n, Nbank, Qbank, Mbank, Rbank, Pbank, finalClock]`.

Its final clock is productEndClock + 2n. The shared physical completion port appends one zero word in ordinary mode, which is identical under the bus's existing trailing-zero padding. The coordinator retains the original 11-word completion JSON shape. The largest new tuple has 12 words; the linked product's existing native receipt has 18. The library's maximum tuple bound of 52 words is unchanged.

## Scan construction

The begin component checks n and bank separation, initializes both carries and starts at digit index 0. The addition carry starts at 0. The comparison carry starts at 1, implementing the ordinary borrow chain for R − M.

For indices 0…n − 1, `wide_remainder_lower` reads Pᵢ, Rᵢ and Mᵢ. It computes Pᵢ + Rᵢ + carry with its full 257-bit result. The low 256 bits are the actual Nᵢ value at both RAM ports; there is no privately supplied numerator value and no separate 256-bit equality circuit. It also propagates the carry of Rᵢ + complement(Mᵢ) + comparisonCarry. All four RAM histories advance together at the current clock, with strictly smaller prior timestamps.

At the first upper digit, the incoming cursor structurally requires comparisonCarry = 0. This is exactly R < M over all n digits. For indices n…2n − 1, only Nᵢ and Pᵢ are read. A zero addition carry wires Nᵢ directly to Pᵢ. A one addition carry uses a checked increment. Separate physical components implement those two cases; the actual incoming carry determines which message can match.

The final components reconstruct the terminal index 2n − 1 at their receive ports and require the final addition carry to be zero. Thus all 2n numerator digits participate, and no high product or carry is truncated. For n = 32 the final index is 63; the protocol never needs an unrepresentable index 64.

The finite rank is 2n − digitIndex. A lower visit requires digitIndex < n; a nonfinal upper visit requires n ≤ digitIndex < 2n − 1. Only the final component consumes index 2n − 1. There is no zero-length request and no cyclic scan.

## Physical input layouts

`wide_remainder_begin` has 10 scalar inputs: the nine request payload words, followed by the actual product end clock.

`wide_remainder_lower` has 21 inputs:

- 0–4: cursor payload `run, frame, productStartClock, currentClock, packed`;
- 5–8: Pᵢ limbs;
- 9–12: Rᵢ limbs;
- 13–16: Mᵢ limbs;
- 17–20: prior timestamps of Nᵢ, Pᵢ, Rᵢ and Mᵢ respectively.

The four upper/final components each have 11 inputs: the five cursor payload words, four Pᵢ limbs, then prior Nᵢ and Pᵢ timestamps. Their names are `wide_remainder_upper_0`, `wide_remainder_upper_1`, `wide_remainder_finish_0` and `wide_remainder_finish_1`.

## Executable witness coordinator

`wide_remainder::execute` accepts a `RemainderJob` containing the existing `ProductJob`, a numerator bank and a remainder bank. The product job's input banks are Q and M, and its output bank is P. The memory snapshot supplies genuine current namespace 0 histories, including independently chosen N, Q, M and R values; unspecified words retain the existing zero-initialized workspace convention.

The coordinator first runs the actual product components. Each native product execution is generated once and reused at its exact named call, checking the target, arguments and output arity. It then consumes that actual completion, continues the same RAM histories through the certificate, validates every local matrix and checks the complete padded message multiset. Incorrect Q/R advice cannot pass by making a host-side integer comparison succeed: the actual N ports, product receipt, comparison carry and complete resource boundary must all match.

The returned report contains the product request, certificate request and completion, remainder digits, actual initial/final touched RAM records, and component visit counts. Returned frames contain the full product and certificate executions. The open control boundary is two incoming requests, 123 and 126, and one outgoing completion 128; product completion 125 and all 124/127 cursors close internally. A caller composes the returned RAM endpoints with its real declaration producers and later consumers.

The small host-only bookkeeping extraction from the product coordinator changes no product matrix, ABI or arithmetic. It exposes actual endpoints and allows the certifier to resume them read-only.

## Rectangular entry and the shared scan

The rectangular product has q quotient digits and m modulus digits, independently in 1…32. Its certificate request is `[132, run, frame, productStartClock, q, m, Nbank, Qbank, Mbank, Rbank, Pbank]`. The additional begin consumes the complete genuine flag 131 product completion, including both lengths, all bank identities and its actual end clock.

The same scan now reads R/M for m lower digits and N/P for all q + m digits. The final index is q + m − 1, canonically carried inside the existing packed word. The rectangular completion is `[133, run, frame, productStartClock, m, Nbank, Qbank, Mbank, Rbank, Pbank, finalClock, q]`, where finalClock = productEndClock + q + m. Its q field is reconstructed from the proven limits, not an independent private hint. Mode and both limits remain bound through every cursor receive and send. The ordinary 126/128 entry and completion retain their original meaning and packet fields.

`wide_remainder::execute_rectangular` accepts a `RectRemainderJob` with the rectangular product job and the same numerator/remainder bank fields. It uses the same actual frame cache, read-only memory continuation, report structure and padded-boundary checker as the ordinary API. The separate rectangular product specification describes the asymmetric initial base-reduction application. Neither entry assumes unused high modulus words are zero: every represented modulus digit is included in its actual product and bound check.

## Measured cost

The focused export contains these seven components; both entry modes use the same five scan components:

| Component | Boolean rows | Boolean terms | Witness words |
| --- | ---: | ---: | ---: |
| ordinary begin | 29 | 122 | 11 |
| lower | 847 | 5,367 | 35 |
| upper carry 0 | 212 | 1,187 | 15 |
| upper carry 1 | 467 | 2,461 | 19 |
| finish carry 0 | 216 | 1,232 | 15 |
| finish carry 1 | 472 | 2,508 | 19 |
| rectangular begin | 51 | 230 | 12 |
| Total static family | 2,294 | 13,107 | — |

A certificate has 2n + 1 visits and no additional native product. Its Boolean row cost is 1,059n + 33, plus 255 for each incrementing nonfinal upper digit and 256 if the final digit increments. Hence its cost lies between 1,059n + 33 and 1,314n + 34.

For distinct Q/M banks, the combined full product and certificate use n² native products and 2n² + 4n + 2 visits. Their Boolean cost lies between 732n² + 1,425n + 65 and 732n² + 1,680n + 66. At n = 32 this is 795,233…803,394 Boolean rows, 1,024 native products and 2,178 visits. These are program costs, not a prover benchmark. General modular multiplication and exponentiation still require an efficient driver and width selection.

## Actual execution evidence and remaining boundary

Temporary on-disk execution harnesses validate full product/certificate matrices and padded multiset closure for modulus 1, zero numerator/remainder, R = M − 1, maximum-width values, carry propagation, leading-zero moduli, allowed quotient-bank aliases, shared-bank squaring and full 64-bit identifiers/clocks. Rejections cover R ≥ M, modulus 0, wrong Q/R, a truncated high numerator, bank alias violations, high carry overflow, clock overflow, changed public memory/completion fields, a mismatching carry component, early termination, noncanonical public cursor bits and omission of the actual product.

Two further traces execute real immutable-source copies, the actual product and certifier, and real scratch declaration/anchor components. Independently calculated final RAM promises close every workspace history after the certificate. Their remaining boundary is the owned copy/product/certificate requests, immutable source endpoints and scratch declaration demand; these are subprogram traces, not a complete MODEXP or root-message proof.

No theorem or source test was added. MODEXP admission, zero/one modulus handling, operand preparation, quotient/remainder witness preparation, repeated squaring, result serialization and ordinary native halt remain separate integration work.
