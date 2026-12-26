# Prover priorities and cost checks

## Candidate for a later experiment — 256-bit EVM shifts

Measure SHL, SHR and SAR against the eight-stage Boolean barrel shifter.
The Osaka key at `96f454b0b391435af81fe8131986d1736b615336` has zero
explicit field targets across 1,035 components. Enabling the first field
rows may introduce a fixed cost. Include it in whole-prover measurements
before deciding whether fewer Boolean products justify the change.

The low eight count bits conditionally shift by 1 through 128 in powers of
two. Any higher bit clears the logical input. SAR broadcasts the sign bit
and XORs that mask before and after SHR. The existing field specialization
only applies to a 64-bit word with six remaining count bits. A possible
experiment would use 64-bit limbs, sharing the count checks and including
the cost of routing bits across limbs. No verifier or DSL primitive change
is part of this experiment.

- Measure isolated cases and the opcode counts in real blocks. Include a
  shift-heavy block and a block without shifts to expose fixed overhead.
- Check counts 0, 1, 63, 64, 65, 127, 128, 191, 192, 255, 256 and 2²⁵⁶ − 1
  with both signs, one-hot boundary bits and dense operands. Validate the
  oversized result, zero for SHL and SHR and the full sign mask for SAR.
- Compare witness bits, Boolean and field targets, unique V-SPARK operations,
  verified proof time and proof size. Count all physical paths even when a
  benchmark never selects them.

The current circuit is defined in
[component-libraries/evm/src/opcodes/word.rs:125-130](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/component-libraries/evm/src/opcodes/word.rs#L125-L130)
and [component-libraries/evm/src/opcodes/word.rs:13-18](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/component-libraries/evm/src/opcodes/word.rs#L13-L18).
See the selection logic in
[src/dsl/build/helpers/shift.rs:98-121](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/src/dsl/build/helpers/shift.rs#L98-L121)
and [src/dsl/build/helpers/shift.rs:147-175](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/src/dsl/build/helpers/shift.rs#L147-L175).
