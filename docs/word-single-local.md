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

The AddCarry64 equation links the original five ports. It checks only bit zero
of outgoing carry and initial residual; it does not add 126 unrelated bit checks.

Mask64 folds raw affine bit views and needs no intermediate witness words.
CodeByte64 packs its 240 nonterminal mux bits into four backend words, and binds
the final eight mux outputs directly to the source result. The last auxiliary
word's high 16 bits are unused and unconstrained; generation sets them to zero.
The source index remains less than 32 and the source result less than 256. See
[Mask64](https://github.com/morgana-gpt/zoltraak/blob/8e315ba46ddcd806499dcd58771982c70f30829c/src/dsl/word/single_local.rs#L98-L145)
and [CodeByte64](https://github.com/morgana-gpt/zoltraak/blob/8e315ba46ddcd806499dcd58771982c70f30829c/src/dsl/word/single_local.rs#L147-L234).

NarrowMul21, inline KeccakF and inline KeccakFBE currently reject explicitly.
They are not replaced with a semantic predicate or a Boolean expansion of field
multiplication. In the checked 379-source catalogue, 357 bodies lower and 22
bodies require those remaining adapters; 305 supported bodies retain native
quadratic rows.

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
