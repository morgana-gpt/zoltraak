# Packed-hot ADD and SUB lowering

This is a bespoke lowering of the current optimistic ADD and SUB descriptors. It reduces the initial generic word-importer layout from 59 physical words to 36. It does not yet provide an execution proof: the dynamic code-byte window still requires its local Boolean lowering. The new implementation is currently unpublished.

## Source and physical words

The source has 25 raw input words, 25 intermediate SSA words and 22 output words. Most source words need not receive independent physical carriers. Logical input and trace values are recovered by a total decoder on the fixed 36-word physical frame. The reviewed source descriptor is matched structurally, including every instruction, zero pin, output position, resource port and call field; a matching name alone is insufficient.

| Physical columns | Contents |
| --- | --- |
| 0–4 | Run, frame, code, clock and program counter |
| 5 | Packed hot carrier: gas32, height11 and paid-memory21 |
| 6 | Code size |
| 7–10 | Current 256-bit code word, in four little-endian limbs |
| 11–14 | Top stack value |
| 15–18 | Lower stack value |
| 19–21 | Previous top-stack, lower-stack and code timestamps |
| 22–25 | ADD/SUB result limbs |
| 26–27 | Successor clock and program counter |
| 28 | Successor packed hot carrier |
| 29–30 | Stack indices h₁ = old height−1 and h₂ = old height−2 |
| 31 | Low five program-counter bits |
| 32 | Fetched successor byte |
| 33–35 | Three timestamp-difference words |

The former dispatch-guess input is unused by the source instructions and observations, so the decoder chooses zero for it. The original raw input/output positions remain available through the logical decoder and diagnostic source evaluation. They are not confused with physical column positions.

## Packed hot update

Write P = g + 2³²h + 2⁴³m on the canonical domain g < 2³², h < 2¹¹ and m < 2²¹. In the word's binary field encoding the three disjoint terms also combine by XOR. Define C = 3 + 2³². One AddCarry64 invocation proves P − C = P′ with a zero borrow out of the complete carrier.

For this subtraction, k = P XOR NOT C XOR P′ is the word of incoming carries. Requiring bits 32 and 43 of k to be one prevents a borrow across the gas and height field boundaries. A single And64 invocation checks both taps. Consequently P′ contains g−3, h−1 and the unchanged memory field. This does not assume that bit projection is F64-linear.

The scalar h₁ is linked to P′ by And64(P′, height-field mask, X³²h₁). Its ten-bit range and AddCarry64(h₂,1,h₁), with no overflow, jointly enforce 2 ≤ old height ≤ 1024. No separate whole-word height-bound comparison or materialized guard flags are needed.

The experimental Lean packing module proves the canonical packing bound, exact decoder, injectivity and the corresponding integer charged-pop identity. These are supporting facts; the full source/target lowering witness has not been instantiated. The generalized word-IR witness requires total finite-frame decoders, an explicit admissible input domain, input-boundary agreement, an injective resource/call port codec, decoded-trace validity, source soundness and completeness on that domain.

## Remaining checks and observations

Four AddCarry64 invocations implement the four-limb arithmetic operation. Each successor clock/counter increment binds its final carry to zero. Three strict timestamp comparisons remain, each using one difference word and one AddCarry64 invocation. Any one of those strict comparisons already implies that the current clock is nonzero, preserving the former nonzero-clock guard without an additional comparison.

One And64 invocation fixes the low five program-counter bits. The high quotient is then an F64-affine view, X⁻⁵(PC XOR low₅), rather than another committed word. The complemented low bits and their shift by three are also affine views because their proved width prevents field reduction. The dynamic byte window is explicitly pending a local Boolean implementation; no word-stage barrel network is assumed efficient or substituted silently.

The compiled resource observations use the existing nine-word packed-control tuple. Stack, code and frame resource tuples retain their owners, indices, timestamps and values. The source's eleven-word control tuple is related through the existing canonical codec. This boundary matters: the raw Lean source pins gas32 and height11 but relies on the control transport for memory21. Arbitrary raw memory words outside that domain are rejected by packed witness generation; raw source evaluation remains total for diagnostics.

## Current evidence and costs

The layout has 11 AddCarry64 invocations, four And64 invocations and one pending six-port byte window: 62 word image ports before implementation-side treatment of public constants. This is 496 bytes per visit for a fully materialized image. The smaller primary frame alone does not establish a proof-time or total-memory improvement over the existing Boolean backend.

On 352 canonical-context boundary cases the source output vectors and admission decisions agree with the generic importer. All 138 admitted cases decode their complete source SSA trace correctly and match the original resource observations after control-tuple encoding. Mutating each of the 14 computed physical words produces 1,932 native relation rejections. The numeric-ID binder is never invoked when a pending proof lowering is present. These are compiler/native-relation diagnostics, not cryptographic verifier acceptance or a formal equivalence proof.
