# Keccak-f in the word DSL

This is one low-level [callable component](Experimental-word-chiplets.md#definition-2-component-and-chiplet) backed by the specialized Keccak protocol. It sits below EVM SHA3, byte absorption and sponge padding. Its lane values occupy the helper component frame; they are not added to the EVM hot context.

## Definition 1. Lane and permutation state

A **lane** is one [64-bit word](Experimental-word-chiplets.md#definition-1-word-and-word-register). A **permutation state** I has 25 lanes, numbered x + 5y. Lane bits are the usual little-endian Keccak z positions. The bit operations of the permutation differ from multiplication in the word field.

## Definition 2. Two-half relation

Let F₀…₁₁ apply the first twelve Keccak-f rounds and F₁₂…₂₃ apply the remaining twelve, with the pinned round constants. The specialized chiplet checks M = F₀…₁₁(I) and O = F₁₂…₂₃(M). Its 75 ports are [I₀… I₂₄, M₀… M₂₄, O₀… O₂₄]. Thus O is the full Keccak-f[1600] result and the auxiliary midpoint M is unique.

## Definition 3. Source instruction and physical layout

The source instruction KeccakF takes 25 affine word expressions and declares 25 named output results. The compiler adds 25 unnamed midpoint words. The physical frame of the shared helper is [input 25, output 25, midpoint 25], while the chiplet port order follows [the relation](#definition-2-two-half-relation). This is one specialized chiplet invocation with 75 image rows. It introduces no Boolean arithmetic chiplet calls.

The [Lean helper source](https://github.com/morgana-gpt/zoltraak/blob/093c3b573999b6b012abd202a893e855c42ea8e7/ZoltraakEVM/ZkEvm/WordDsl/Keccak.lean#L13-L32) exports the callable keccak_f1600 with 25 arguments and 25 results. Midpoints are implementation auxiliaries and never enter that call ABI. The [Rust compiler](https://github.com/morgana-gpt/zoltraak/blob/093c3b573999b6b012abd202a893e855c42ea8e7/src/dsl/word.rs#L998-L1001) supplies the matching port order. Native witness generation computes both half states in one pass; the native relation diagnostic remains separate from cryptographic verification.

## Definition 4. Authenticated implementation

The [specialized adapter](https://github.com/morgana-gpt/zoltraak/blob/e0bb86ba259bfa77444d803a106e95999ba3d174/benchmarks/word-chiplets/results/2026-12-18-keccak-adapter-checks/README.md#L3-L25) runs the pinned donor GKR on the existing parent transcript after the original word commitment. It returns ordinary and additive claims on the original 75 ports. Existing tilings and the field-linear matrix authenticate those claims against the same commitment. No additional commitment or donor PCS invocation is introduced.

The donor pads to at least 512 permutations and includes the true zero-input midpoint/output in that padding. Global transport padding is zero. The adapter corrects the resulting public constants explicitly, including raw slice corrections before the additive map. A mixed local claim keeps its whole target through the staged frontier.

The current local batch cap is 2²⁰ live permutations. Public chunking for larger families is pending. This resource limit is not an EVM gas rule or a general word-registry limit. Sparse small-call performance is not established by the minimum vector width.

## Definition 5. Lowering contract and evidence

The required source contract is: for every 25-word input I, the shared callable returns exactly O = Keccak-f[1600](I), with its unique midpoint as auxiliary data. Public-call receipts bind these arguments/results, and cryptographic acceptance additionally relies on the specialized protocol and final committed-word opening. No formal Lean soundness theorem is claimed in this implementation checkpoint.

The exported Lean source, compiler layout and actual public-call proofs are recorded in [keccak-dsl-validation.json](../benchmarks/word-chiplets/keccak-dsl-validation.json). Three complete proofs pass with dense, direct and native-bypass closings; three generated wrong-midpoint proofs and trailing-data controls reject. Each helper call has 75 primary words, 50 semantic source-trace words and 25 midpoint auxiliaries. Native midpoint/output values separately match the optimized pinned trace for 1,858 states, including every input bit basis vector.

The separate adapter suite covers zero/odd/ragged counts, 511/512/513 boundaries, false input/midpoint/output advice, nonunit affine maps and actual paired receipts. Existing no-Keccak proof streams, including permutation-side id 17, remain unchanged. These checks establish the stated executable boundary; EVM SHA3, sponge padding, code/storage authentication, larger-family chunking and complete EVM execution remain outstanding.
