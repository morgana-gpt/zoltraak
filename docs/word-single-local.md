# Canonical word sources to one mixed local relation

This compiler keeps the canonical word DSL's source meaning and generates a
local constraint relation for each source component. It does not turn every
operation into a separately dispatched chiplet. Native F64 multiplication
stays native; integer addition, bitwise operations and byte selection use
Boolean equations on bit views of the same physical words.

The executable proof bridge currently uses the old mixed Rs64 protocol. That
bridge is an intermediate correctness check: its old opening still ring-switches
the combined contraction, and its Boolean-prefix packing transposes bits across
instances. It is **not** the requested endpoint with a raw word commitment and
ring-switching restricted to Boolean images. That endpoint requires the separate
native-word and Boolean contractions described in the
[split endpoint plan](https://github.com/morgana-gpt/zoltraak/blob/c1f0d36fd2a8d5318311aa7105e7d4fd412ccc16/docs/word-single-tiling-split-endpoint.md#L3-L49).

## Source frame and backend frame

A **source frame** is the complete `Compiled` witness vector produced by the
canonical source generator, including its unnamed auxiliary words. A **backend
frame** contains every source-frame word exactly once in a fixed public order,
followed or interspersed with explicitly described backend-only auxiliaries.
The Boolean-used words form a prefix for the old mixed relation; the remaining
words form its native suffix. This is a physical word permutation, not an
additional copy of source variables.

`project_frame` applies that permutation and deterministically generates backend
auxiliaries. `restore_frame` drops only those auxiliaries and inverts the
permutation. Original hidden auxiliary roles remain explicit. The unused high
bits of discarded carry words are retained without new range constraints.
See the [types](https://github.com/morgana-gpt/zoltraak/blob/8e315ba46ddcd806499dcd58771982c70f30829c/src/dsl/word/single_local.rs#L14-L51)
and [projection methods](https://github.com/morgana-gpt/zoltraak/blob/8e315ba46ddcd806499dcd58771982c70f30829c/src/dsl/word/single_local.rs#L236-L290).

`native_word_rows` and `native_word_affine` address **backend raw-word columns**,
including words that also have Boolean bit views. They do not use the old
relation's reconstructed bit-column numbering. The new closing protocol can
therefore retain a direct native frontier for both local field equations and
gamma-weighted resource/call packets. The separate legacy relation reconstructs
Boolean-prefix words from 64 basis terms only for the stock proof bridge.

For a K-affine operand with arbitrary field coefficients, the Boolean relation
uses its exact GF(2)-linear bit image. A coefficient is multiplied by each
polynomial-basis vector modulo X⁶⁴ + X⁴ + X³ + X + 1. A field multiplication
coefficient is never interpreted as an integer shift. See
[bit-image expansion](https://github.com/morgana-gpt/zoltraak/blob/8e315ba46ddcd806499dcd58771982c70f30829c/src/dsl/word/single_local.rs#L291-L320).

## Supported local constructions

| Canonical relation | Local implementation | Added backend words |
| --- | --- | ---: |
| FieldMul64 | One native F64 quadratic row | 0 |
| And64 | One Boolean product per retained output bit | 0 |
| AddCarry64 | 64 Boolean carry equations and one initial-residual bit check | 0 |
| Mask64, either public style | 63 fold products, a terminal bit check and amount range checks | 0 |
| CodeByte64 | Five mux stages, 248 products, index/result upper-bit checks | 4 |
| NarrowMul21 | Fixed 21-by-21-bit integer carry-save circuit and full operand/result bounds | 14 |

The AddCarry64 equation links the original five ports. It checks only bit zero
of outgoing carry and initial residual; it does not add 126 unrelated bit checks.

Mask64 folds raw affine bit views and needs no intermediate witness words.
CodeByte64 packs its 240 nonterminal mux bits into four backend words, and binds
the final eight mux outputs directly to the source result. The last auxiliary
word's high 16 bits are unused and unconstrained; generation sets them to zero.
The source index remains less than 32 and the source result less than 256. See
[Mask64](https://github.com/morgana-gpt/zoltraak/blob/8e315ba46ddcd806499dcd58771982c70f30829c/src/dsl/word/single_local.rs#L98-L145)
and [CodeByte64](https://github.com/morgana-gpt/zoltraak/blob/8e315ba46ddcd806499dcd58771982c70f30829c/src/dsl/word/single_local.rs#L147-L234).

Inline KeccakF and inline KeccakFBE currently reject explicitly. They are not
replaced with a semantic predicate or a Boolean expansion of field
multiplication. The initial CodeByte/Mask gate below covered 357 bodies in the
379-source catalogue. Adding NarrowMul21 brings that to 361 supported bodies;
the remaining 18 require the distinguished Keccak adapters.

## Checked executable scope

The [retained fixture](https://github.com/morgana-gpt/zoltraak/blob/7ae90ae00f8923e21ce0c4276d84ccb98403295d/benchmarks/word-chiplets/single_local_evm_check.rs#L1-L298)
checks the generated local relation independently, then proves an actual existing
EVM loop through `StockMixedProgram`. It uses the existing direct-word source
and real control, stack, code and jump-bitmap boundaries. The loop includes
PUSH, ADD, XOR, SUB, DUP, SWAP, JUMPDEST, JUMPI, POP and STOP; the active catalogue
subset contains 12 source conformations. The explicit public boundary remains
the input authority; no transaction, signature or state-root admission is claimed.

The release build and verifier-only consumer check passed. The row oracle
matched 1,071 generated admission decisions. Both Mask styles and arbitrary
nonunit field-affine operands passed 256 positive cases plus altered-result and
range controls. CodeByte passed 192 positive cases plus result, index and internal
mux controls. Altering the unused upper auxiliary bits remained accepted in all
192 corresponding cases, without changing the restored source frame.

| Loop iterations | Opcode visits | Original source words | Backend words, excluding public wrapper | Proof bytes |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 17 | 785 | 849 | 66,425 |
| 3 | 43 | 2,005 | 2,173 | 70,129 |

Both complete proofs verify. A changed actual fetch mux wire and a changed ADD
result produce rejected proofs. These word totals count logical unpadded frames;
the stock backend has its own old packing and padding. They are not claimed as
the final raw-word commitment size or a performance comparison.

The machine-readable record is
`benchmarks/word-chiplets/results/single-local-code-mask-v1.json`.
The frozen actual 92-library manifest, Cargo output, verifier-only log, proof
streams and fixture logs are retained under
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/single-local-code-mask-v1`.
The source/compiler commit is `89ba3a550802e33dd5e0588593a08c25ad75ce0f`;
the standalone fixture commit is `7ae90ae00f8923e21ce0c4276d84ccb98403295d`.

## Finite NarrowMul21 lowering and actual MSTORE segment

NarrowMul21 means a < 2²¹, b < 2²¹ and c = a·b as integers. Its local
implementation reuses the existing fixed partial-product/carry-save circuit.
Each of its 896 nonterminal nonlinear outputs occupies one packed auxiliary
bit: exactly 14 backend words, with no unused bits. Affine pass-throughs are
inlined only between these nonlinear cuts. The last 42 quadratic residuals and
the initial-carry residual are checked against zero directly; they need no new
output words. All 108 high bits outside the 21/21/42 port bounds are checked.
See the [row lowering and deterministic generation](https://github.com/morgana-gpt/zoltraak/blob/d6a490e17c9965abeed8506d3cd82fbfef6929e1/src/dsl/word/single_local.rs#L223-L328).

For three independent unit-coefficient ports this gives 938 product rows, one
terminal linear row and 108 range rows: 1,047 rows total. There are 11,065
affine wire terms across A, B and C; the largest form has 81 terms. The
intentionally dense nonunit-coefficient probe has the same rows and auxiliary
words, with 39,896 affine wire terms and the same maximum form length. These
counts include constants only through the forms' separate constant fields.
Integer multiplication is not replaced by multiplication in F64.

The [independent fixture](https://github.com/morgana-gpt/zoltraak/blob/e32ca14e25309771142a339d761e86fd2f50236a/benchmarks/word-chiplets/single_local_narrow_check.rs#L1-L376)
checks 84 literal-reference products, including zero, maximum operands, powers
of two and fixed pseudorandom pairs. It rejects all 3,528 single product-bit
changes, all 1,792 internal auxiliary-bit changes and 52 malformed high-range
cases. Unit and nonunit affine-port batches each produce accepted complete
proofs. Altered product/operand/auxiliary proofs are generated with matching
public arguments/results where appropriate, so local arithmetic cannot hide
behind an unrelated boundary mismatch.

The third accepted complete proof uses the original MSTORE segment from the
retained Scroll message: offset 64, value 128, old paid extent zero and 46 gas.
The actual `memory_expand` receipt is
`[43,0,64,0,0,0,32,0,0,0] → [34,3]`.
The source writes `[128,0,0,0]` to RAM cell 2 at clock 12 and resumes at the
original following PUSH1, with clock 13, PC 6 and 34 gas. Source/control/stack/
RAM/code snapshots remain explicit public input/output authority. The helper
receipt is closed by the real memory-growth implementation, not a private
external callee. This is one 12-gas opcode segment; the full original message
has 52 execution gas. It makes no signed-transaction admission claim.

| Segment component | Source words | Backend words | Added words |
| --- | ---: | ---: | ---: |
| MSTORE aligned/general growth | 46 | 50 | 4 for successor CodeByte |
| memory_grow | 25 | 53 | 28 for two complete NarrowMul21 squares |

The segment proof has 64,593 bytes. Across the three new complete proofs,
ten generated false proofs reject, including a changed square auxiliary and
a forged locally valid gas result with its public history endpoint changed
to match; the real charging receipt still rejects it. The verifier-only build
passes. The 17- and 43-visit prior EVM streams remain byte-identical, and 1,083
generated catalogue decisions match the independent row evaluator.

These remain stock-intermediate correctness checks, with the old packing and
opening limitation stated above. The extra words are an explicit cost of this
finite local R1CS lowering; no timing or efficiency improvement is claimed.
The machine-readable record is
`benchmarks/word-chiplets/results/single-local-narrow-v1.json`.
The frozen 92-library manifest, exact input hashes, three valid and ten false
proof streams, retained byte comparisons and logs are under
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/single-local-narrow-v1`.
