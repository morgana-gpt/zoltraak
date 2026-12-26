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

## How to compare changes

Start with the [block replay guide](bitz-blocks.md#replay). Export static
sizes and save one verified proof per workload. Use the file from the same
key for each proof. Matching array lengths alone cannot identify the key.

```sh
python3 scripts/profile_components.py after.json block.proof --baseline before.json
python3 scripts/profile_components.py after.json block.proof --by witness_bits
python3 scripts/profile_components.py after.json block.proof --by io_bits
```

The program totals sum every physical component once. The V-SPARK count
includes each shared definition once. Adding component counts would
overstate its size. The metric counts operations in the description,
independently of the number of executions. Compare Boolean and field
targets separately since they use different units and have different
proving costs. A new nonzero metric needs explicit review when the
baseline is zero.

For a proof, the report multiplies each physical path's live size by
its actual calls. It also computes a bound by taking the largest path
of each symbol for every call to that symbol, including paths unused
in this run. The bound holds for this vector of call counts. The path
choices can be mutually exclusive, and changing the input can change
the number of calls. It is not a block gas bound or a wall-time bound.

### Input sensitivity

Compare two verified workloads with the same matrix, 4,096 Boolean
targets, 192 witness bits and two matching tuples per instance. In the
uniform case all three words are ones. In the dense case the first two
words vary by instance and the third is their bitwise AND. Each group
rotates the input bits. Report both cases, especially when optimizing
constant operands. Include sizes on both sides of a power of two.

```sh
export RUSTFLAGS="-C target-cpu=native" RAYON_NUM_THREADS=12
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
cargo run --locked --release --example prover_cost -- --stress 5 4096 4097 65536 131071
cargo run --locked --release --manifest-path bitz/Cargo.toml --example mul_cost -- --dense 3 65536 65537 131072
```

The dense Mul256 case fills the upper 192 bits of the multiplier. The
lower limb stays odd so that carry propagation in the reference product
is fixed. The power-of-two padding domain is less than twice the live
count. Whole skipped groups are identities. The scratch allocation
rounds the live count to a divisor of the padded domain, so cold scratch
is at most 4 KiB times the padded count and less than 8 KiB per live
multiplication. This covers the GKR workspace alone.
