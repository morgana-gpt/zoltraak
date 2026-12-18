# Complete gas/price product comparison: source-only plan

The preserved stock mixed-Rs64 backend is a valid complete-proof comparator for
the checked `gas_price_product` callable. It lowers the same source relation,
binds the same five arguments and five complete result limbs, commits its
additional Boolean auxiliaries and performs the full stock proof. It remains
the stock bit-view tiling/whole-opening ring-switch path; it is not the
unbuilt raw-word endpoint. No benchmark has run for this plan.

The [checked source](https://github.com/morgana-gpt/zoltraak/blob/bc1bed065179ce4188dfefbbc60b5df88badda41/ZoltraakEVM/ZkEvm/WordDsl/GasPriceProduct.lean#L21-L121)
implements ordinary gas_u32 × price_u256 with five complete output limbs. It
has 108 named primary words and 365 arithmetic image words: 26 Narrow21 calls,
25 Add calls and 54 And calls. It has no resource interactions, child calls,
Keccak operation or external arithmetic service. The product's high limb must
remain observable; a modulo-2^256 multiplication is a different relation.

## Valid comparison boundary

Extract only this exact Source object from the checked 43-record export. Both
backends receive the same one-component source, input records and public
`gas_price_product(5 arguments) → (5 result limbs)` receipt multiset. Header parsers and
unvisited unrelated helpers are not part of this pure-body comparison. No
private wrapper may supply an otherwise unproved result.

The old bridge authenticates exact argument/result arities and distinct call
and resource packet domains. Its public boundary packets are constants in the
key, and it consumes a real legacy entry marker. Its
[complete proving composition](https://github.com/morgana-gpt/zoltraak/blob/e32ca14e25309771142a339d761e86fd2f50236a/src/dsl/word/single_tiling.rs#L283-L315)
is projection, `pack_frames`, `prove_owned`, then actual verification. The
synthetic entry has one word total, not one word per multiplication. It must
be included in the old materialization/commitment accounting.

Use three separately labelled modes:

| Mode | Frozen runtime | Purpose |
| --- | --- | --- |
| Old stock Boolean/Rs64 | e32ca14e25309771142a339d761e86fd2f50236a | Complete old proof with finite Narrow21 lowering |
| Word staged | 6e76228a60c9d9e8301d9d367de0d2d4b3a33788 | Existing chiplet proofs with the established staged transport |
| Word repeated | 6e76228a60c9d9e8301d9d367de0d2d4b3a33788 | Current repeated-block transport prototype |

The two word modes select either `with_staged_native_bypass()` or
`with_repeated_blocks()`; they cannot be combined. T2 is a transport control,
not a replacement mixed into the repeated-mode result. Different protocol
keys and proof formats mean cross-backend proof-byte identity is not expected.

## Shared semantics versus committed materialization

Generate independent ordinary-integer expectations from gas and all four price
limbs. Feed the identical five semantic input words to each frozen compiler.
Before timing, require byte-identical 108-word source frames, identical five
results and identical public receipt JSON. Keep every admission check enabled.

The old Narrow21 adapter commits fourteen packed auxiliary words per call.
Its [projection and restore maps](https://github.com/morgana-gpt/zoltraak/blob/d6a490e17c9965abeed8506d3cd82fbfef6929e1/src/dsl/word/single_local.rs#L369-L397)
preserve original words once and derive the separate circuit auxiliaries.
Thus this source is expected to have 364 backend-only words and 472 backend
words per record, versus 108 original source-frame words. This count is derived from source
inspection; actual lowering, row counts and packing remain a required gate.

Report actual Boolean/nonlinear rows, affine term counts and maximum form
length. The old row domain is rounded to a power of two, but the engine retains
ragged real rows; do not interpret the padded row domain as doubled initial ABC
storage. Nonunit field-affine operands must retain their exact GF(2)-linear bit
images, not be treated as Boolean coefficients.

For each mode, separately record source frames, projected backend frames,
packed/committed words, PCS written/domain words, public matrix/key footprint,
arithmetic image words, padded family words and peak resident memory. The new
365 image words are not 365 extra committed source words. They and the local
GKR working state still consume real preparation memory. The old 472N+1 raw
backend words are not automatically its final padded commitment length; record
the actual result of `pack_frames` and PCS configuration.

## Provenance and security

The actual old frozen runtime is
`single-local-narrow-v1/runtime-manifest.json`, compiled at e32ca14, not the
documentation-only 140c75e commit. The word reference is
`repeated-functional-adjoint-v1/runtime-manifest.json`, compiled at 6e76228.
Both are retained under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/`.
The [source inventory](../benchmarks/word-chiplets/gas-product-comparison-plan.json)
pins their manifest and selected actual library hashes.

Source inspection finds identical old verifier/kernel code and identical
Narrow21/GKR arithmetic between those commits. The common word compiler differs
only by exports of the old adapter modules. Actual field, PCS, verifier,
transcript, parallel, donor and Keccak-hash library package IDs and file hashes
match. Both RCS builds use the same feature set, native CPU generation and
prover support. Keccak-f is not exercised by this body; donor provenance parity
does not turn this into a Keccak benchmark.

Set old `log_inv_rate = 1`, matching the word PCS's fixed rate. Retain every
challenge, grind, Boolean/GKR layer, endpoint normalization, permutation check,
commitment, sumcheck and PCS opening. Use four native workers, four Rayon workers,
System allocation and a 24 GiB process cap. Hash-check all actual libraries and
compiler settings again before any native gate or measurement.

## Proposed bounded measurements

Start with 128, 512 and 2,048 multiplications. Each data set includes zero/max
inputs, complete products above 2^256 and independent full-width random values;
the remaining records are not repetitions of one easy scalar. Use one warmup
and four distinct deterministic measured salts, with a balanced mode order and
only one active native request. Preserve per-process warmup boundaries if
separate frozen-library executables are used.

Measure source compilation and count/public-boundary key preparation separately.
Both keys depend on the public receipt list; do not hide one side's O(N)
public-boundary preparation behind a prepared-key-only result. Report both
prepared proving and a fresh-key execution-to-proof total.

For old prepared proving, time `project_frames`, `pack_frames` and
`verifier().prove_owned(...)` exactly once each, then verify through the actual
stock verifier. Calling `StockMixedProgram::prove` after already projecting would
duplicate that work and distort the result. For word proving, use the existing
`prove_profiled` API. Common source witness generation remains separate from
old auxiliary generation and transport packing.
Keep the complete generated source frames alive on both sides; do not introduce
an input-only retention optimization or silently change the stock projection's
memory lifetime for this comparison.

Retain complete wall time as the primary result. Also report preparation,
commitment, local arithmetic (old common layer versus separately named word
families), transport/contraction/normalization, final sumcheck and PCS spans.
Use disjoint stage totals or explicit inclusive/exclusive trees; do not sum
nested spans or compare old whole arithmetic against only the new Narrow21
subprotocol. Verify every measured proof outside its proving timer and retain
input, source-frame, projected-frame, public-boundary and proof hashes.

Before timing, gate the selected source under both backends against independent
bigint results and the existing product edge cases. Generate actual false
proofs for changed public low/top/high result limbs and intermediate product or
carry mutations. Check invalid gas bit 32 and high-word gas values even with
matching source-computed public results. Mutate an old committed Narrow21
auxiliary and confirm its constraint is checked. Record early prover refusal
separately from an emitted false proof; neither may be silently counted as the
other.

This plan isolates a real pure arithmetic body. Gas is an input integer here,
not measured EVM execution gas. No gas/s, full EVM/transaction/block performance,
affordability/prepayment, or final single-tiling architecture claim follows.
The 415-source integration remains unchanged. There is no expected-win claim:
dedicated local GKR, image materialization and closing can offset the smaller
committed primary witness.
