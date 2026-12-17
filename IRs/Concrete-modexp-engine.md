# Concrete Osaka MODEXP execution

## Function and admitted input

The precompile computes Xᴱ mod M and returns exactly the declared modulus length mLen in big-endian byte order, including leading zeros. A zero-length modulus returns an empty byte string. A zero-valued modulus returns mLen zero bytes. Operands are the three declared byte strings following the 96-byte length header; missing input bytes are right-padded with zeros. Each declared operand length is at most 1,024 bytes.

The engine consumes the private funded cursor 122 from the [Osaka admission family](Concrete-modexp-admission.md). Here **funded** means that the full header passed the operand-length caps and the exact Osaka quote was already deducted from the supplied gas. It does not mean a separate permission or a balance check. The engine preserves that remaining gas; it does not recompute gas from significant operand widths. In particular, an all-zero exponent declared as 1,024 bytes still pays the quote for that declared length and its actual first 32 head bytes.

The maintained `modexp_engine::execute` API begins with the actual native request 30, runs that admission family and completes with ordinary native halt 16. It also retains the source descriptor's genuine cold-history access. It never admits a privately fabricated funded cursor as a public input.

## Private integers and bank lifetime

Let B = 2²⁵⁶. Private integers use little-endian arrays of EVM words: V = Σᵢ vᵢBⁱ, with four low-first 64-bit limbs per word. A nonzero integer's significant width is the unique w with Bʷ⁻¹ ≤ V < Bʷ; zero has width 0.

The native frame owns eight banks of 64 namespace 0 words each. A 512-word scratch declaration bound suffices; this is private implementation RAM, not EVM paid-memory expansion.

| Bank | Use |
| --- | --- |
| 0 | Prepared base, then one accumulator/remainder bank |
| 1 | Prepared exponent |
| 2 | Prepared modulus, unchanged after normalization |
| 3 | Quotient advice |
| 4 | Alternate accumulator/remainder bank |
| 5 | Full numerator product, then stable serialized output |
| 6 | Full Q·M product |
| 7 | Reduced base, unchanged during exponentiation |

The input source is namespace 0 or 2. Its owner, byte offset and original descriptor length keep all 64 bits. A nonempty RAM input belongs to a different owner from the native frame, as checked by admission. Original inputs may be much longer than the three operands. Only the relevant declared operand bytes are copied; no raw input-length cap is inferred from gas. Source-address addition is checked only when a nonempty part of the source slice is actually accessed.

The frame's scratch histories begin at genuine zero declarations. They remain owned by this invocation until its consumers finish. All active prior timestamps strictly precede their current access, and clock increments reject wrap. Identifiers and clocks are never narrowed. The returned output view must remain stable through caller copies or public hashing; final declarations close at the actual later consumer timestamps.

## Operand preparation and exceptional order

Preparation copies and normalizes M, then E, then X. A byte operand of length L is copied into its bank starting at padding offset (32 − (L mod 32)) mod 32. Thus the first partial word is right-aligned against genuine zero scratch bytes. A ranked pair-swap loop reverses word order while keeping each word's numeric byte order. Its center case reads one word once, and its empty case accesses no RAM.

The same visits derive significant width from actual words. The left half is scanned from its most significant word downward, retaining its first nonzero digit; the right half is scanned upward, retaining its highest nonzero digit. Their final combination determines the exact significant width. It is not a free private length hint.

The result cases occur in this order:

1. M = 0 or M = 1: output zeros, without exponent/base preparation.
2. E = 0 with M > 1: output one, including when X = 0.
3. X = 0 with E > 0: output zeros.
4. X = 1 with E > 0 and M > 1: output one.
5. Otherwise reduce the base and run repeated squaring.

The normal modulus case explicitly establishes M > 1. Length caps and the paid quote precede every case above, including an empty output.

## Initial reduction and repeated squaring

Let b and m be the actual significant base and modulus widths. If b < m, X < M, so actual RAM copying installs X directly into bank 7. Higher unused words in that fresh bank remain bound by zero declarations and subsequent genuine history accesses.

Otherwise the initial quotient fits q = b − m + 1 digits. Actual Q/R advice writes precede the rectangular product and certificate. Those components establish X = Q·M + R and R < M across q + m = b + 1 digits. The leading numerator digit is included rather than silently discarded. Since b ≤ 32, the initial rectangular product needs at most 272 native full products; both extreme shapes (q,m) = (1,32) and (32,1) need only 32.

For an ordinary modular operation A,C < M, the full numerator A·C has 2m digits and its quotient is < M. The equal-width full product and certificate therefore use m digits for Q/M/R and bind every numerator digit. The driver does not shrink this certificate and accidentally omit high numerator words. It writes all candidate quotient/remainder digits through actual RAM ports before requesting certification. CPU arbitrary-precision division provides untrusted advice only; a wrong candidate must still satisfy the full product, carry, strict remainder bound and resource histories.

The exponent starts at its most significant one bit with the reduced base as accumulator. Each remaining bit performs a square and, exactly when that actual bit is one, a further multiplication by the reduced base. Exponent 1 therefore needs no square. Exponent-word loads process all 256 bits, including entirely zero middle words. The initial nonzero head uses a one-hot power of two and one exact full-product receipt to normalize its leading zeros. An exhausted word is structurally zero at the load/finish boundary.

Residues alternate between banks 0 and 4. A completed certificate changes the accumulator bank identifier; there is no per-operation copy of the residue. Gas, input descriptors and declared lengths are suspended outside the limb/product loops. The pending exponent state is suspended once per modular operation and is not carried through every product term.

## Protocol packets and ranks

A component is one fixed matrix and its ports; a visit is one execution of that component. This driver adds 33 components and reserves every value emitted on flags 134–140.

| Flag | Packet |
| --- | --- |
| 134 | `[134, run, frame, gasSizePacked, outputStartClock]` |
| 135 | `[135, run, frame, stageTicket, sourceNamespace, sourceOwner, sourceOffset, originalLength, packed]` |
| 136 | `[136, run, frame, startClock, currentClock, packed]` |
| 137 | `[137, run, frame, currentClock, shiftedExponent4, packed]` |
| 138 | `[138, run, frame, stageStartClock, nextExponent4, packed]` |
| 139 | `[139, run, frame, startClock, currentClock, packed]` |
| 140 | `[140, run, frame, startClock, currentClock, packed]` |

In 134, gas uses bits 0–31 and declared mLen uses bits 32–42. The initial output start clock is literal zero. Output launch consumes that fact and emits a positive actual start clock; retirement consumes it once. There is no identical read/re-emit pair that could bootstrap an unrooted context.

In 135, bLen/eLen/mLen occupy 11 bits each at offsets 0/11/22; the stage uses three bits at 33, and modulus/exponent significant widths use six bits each at 36/42. Bits 48–63 are zero. The six stages are M-copy, M-normalize, E-copy, E-normalize, X-copy and X-normalize. Copy joins strictly advance the stage and bind actual completion clocks; the final preparation case retires the full descriptor.

Normalization's packed word contains a done bit, two-bit operand role and four six-bit fields for word count, pair index and the two significant-width counters. Its pair index advances toward the center. A preparation join reconstructs the exact terminal index ceil(wordCount/2), preventing an early summary.

The exponent word index, remaining-bit count, modulus width and accumulator bank fit in 25 packed bits. A bit step decreases the remaining exponent. A word load preserves the mathematical bit count while changing the exhausted/load phase to a loaded phase and decreasing the word index; that phase distinction supplies the secondary rank. Square/multiply continuations have a finite pending-operation/phase rank before returning to a smaller exponent state.

Advice writes advance one index toward max(q,m), with separate both/quotient-only/remainder-only components. Thus inactive banks need neither data muxes nor redundant memory records. Output writes similarly advance one index toward the declared output word count. Existing product/certificate ranks handle their internal visits. Zero widths route around those APIs. These ranks exclude detached permutation cycles throughout the new protocols.

Every receive reconstructs packed metadata canonically. Padding bits cannot become independent public counters or flags. Product and certificate interfaces 123–133 remain fully qualified; no native product completion is guessed or reused twice.

## Nonzero exponent-head normalization

The head component takes eight-bit shift advice s and constructs the exact one-hot factor 2ˢ. A shared decoder splits each prefix indicator into its selected child and the XOR-complement child, requiring only one product per nonconstant split. The fixed named `integer_mul256_wide` call must return a zero high half and a low half whose MSB is structurally one. Thus 2²⁵⁵ ≤ Etop·2ˢ < 2²⁵⁶, which uniquely determines s = clz(Etop). The remaining count 255 − s is bitwise complement on eight bits, and dropping the leading one is fixed wiring.

The source word, all four factor limbs and all eight actual product result limbs participate in the genuine receipt. Shift/aligned-word advice is not an oracle. The private aligned hint's top bit is discarded and replaced by literal one at the receipt. False shifts, a zero head, changed lower result bits or a false public bit count cannot close that receipt/boundary. Zero-valued exponents are handled earlier; zero *subsequent* words retain the separate unchanged 256-bit load case.

Only the nonzero head matrix changes from the baseline family; all other 32 matrices remain identical. Hot packets, gas, output and execution/resource clocks are unchanged. The physical head inputs grow from 13 to 18: existing inputs plus shift at 13 and four aligned limbs at 14–17. The additional native frame has 16 words, so the complete local head frame storage changes from 91 words to 20 + 16 = 36. The focused exporter accepts an optional `head` selector for this single replacement definition.

## Stable output

The output family writes ceil(mLen/32) words into bank 5. Ordinary results read accumulator digits in reverse order. Words above the significant modulus width are written as literal zero, regardless of stale private-bank contents. Constant cases use literal zero/one outputs and perform no residue reads or arithmetic calls.

Halt status 0 means success, status 1 means REVERT and status 2 means exception. This precompile emits only success 0 or admission exception 2.

The halt is `[16, run, frame, endClock, 0, gasAfter, frame, 10240 + padding, mLen]`, with padding = (32 − (mLen mod 32)) mod 32. The empty case has output owner/offset/size all zero. This binds partial-word alignment and the declared byte count, rather than returning a rounded word count.

Explicit constant writes are an encoding and lifetime simplification. An untouched bank backed by owned genuine zero declarations would already be bound through its histories. Here each constant output word has one actual target history interaction; it advances the clock and adds one visit. A literal-one word uses 169 Boolean rows and a zero word uses 184; neither reads a residue. This cost is included in the execution measurements.

## Executable boundary and measured cost

The coordinator composes actual admission, copies, normalization, native numerator products, advice writes, Q·M products, certificates, output materialization and halt. Every subprogram request is matched against the exact emitted packet. It continues actual memory endpoints, validates local matrices and checks the complete padded message multiset. Its accepted boundary is only the incoming Native30 request plus actual initial memory histories, and the outgoing halt16 plus latest memory histories. No funded cursor, copy continuation, arithmetic request or private context escapes.

The driver family totals 7,071 Boolean rows / 35,459 terms. The largest new tuple has 12 words; existing native receipts have 18, preserving the library's 52-word maximum. The nonzero exponent head costs 384 rows / 1,649 terms / 20 witness words plus one native full product, replacing the baseline 5,235 rows / 34,054 terms / 91 witness words. It saves 4,851 Boolean rows and adds exactly one native product and one visit per nondegenerate invocation. Copy fragments and the admission quote remain their existing independent costs.

Representative complete arithmetic/input executions, excluding later declarations:

| Case | Boolean rows | Visits | Native full products |
| --- | ---: | ---: | ---: |
| 7¹³ mod 17, one-byte output | 53,030 | 130 | 13 |
| 1,024-byte base and one-byte modulus | 146,940 | 297 | 40 |
| 1,024-byte base/modulus, exponent 5 | 4,189,549 | 11,318 | 5,186 |
| Full 8,192-bit exponent, one-byte modulus | 31,420,917 | 147,558 | 16,385 |
| Declared 1,024-byte base/exponent/modulus with X = 1 | 217,227 | 200 | 1 |

The counts include the admission quote's native product. They are program costs, not prover benchmarks. Full simultaneous maximum-width operands and dense maximum-length exponent remain expensive and are not benchmarked here. Sparse residues currently pay the modulus-width product bound; zero-factor/product-width conformations remain useful program optimization work.

Forty-four actual complete cases cover degeneracy order, all relevant partial-word output boundaries, unequal widths, leading zeros, 1,024-byte operands, nondegenerate 8,192-bit exponent execution, word loads with zero middle words, truncated input, full 64-bit source offsets/lengths, exact gas/OOG and cap-before-empty behavior. Independent integer exponentiation fixes the expected output/gas. Boundary mutations and omitted advice/native/multiply/output visits reject; a nonmonotone descriptor rejects an actual matrix check.

Three further traces execute genuine root frame initialization and native launch, the complete precompile, the root halt adapter, scratch declarations for namespaces 0/4 and authoritative literal input declarations. Their only inputs are an owned frameInit91 capability, actual declaration demands and independently fixed literal101 words; the result71 is their only output. All private histories close, with 312 visits across those traces. This is still a subprogram boundary: public message/environment admission, account/state-root binding, transaction fees/refund caps and the whole-message backend proof are separate composition work.

No source test or theorem was added. The pinned `num-bigint = 0.4.8` dependency generates Q/R witness values and supplies no semantic acceptance oracle. Keccak remains distinguished; this engine adds no new cryptographic relation or Boolean multiplier backend.
