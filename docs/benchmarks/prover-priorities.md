# Prover priorities and cost checks

## Size of the Osaka program

The comparison covers every physical path in the registry. Both versions
use the same verifier, DSL primitives and 64-bit host. The earlier RCS is
from `1aef7c3dcdffac1a1520c48fd0044d80dcec3ceb`. The updated RCS is
from `b91e9b19f90cca749ed06ee41ed28b60ae7ba958`.

| Static measure | Earlier | Updated | Change |
| --- | ---: | ---: | ---: |
| Physical components | 1,035 | 1,038 | +3 |
| Witness bits | 10,994,706 | 10,919,724 | −0.68% |
| Boolean targets | 5,215,085 | 5,129,399 | −1.64% |
| Field targets | 0 | 0 | 0 |
| I/O bits | 15,737,339 | 15,746,189 | +0.06% |
| Distinct V-SPARK operations | 703,934 | 703,274 | −0.09% |
| V-SPARK description bytes | 14,860,992 | 14,768,936 | −0.62% |

The [timing export](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/examples/evm_block/src/lib.rs#L64-L83)
reports static bytes from the generated V-SPARK program. This
[size calculation](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/src/dsl/build/vspark/export.rs#L50-L85)
includes dictionary entries, child placements and constant slices before
compiler pooling. The earlier program was measured with the same function.
These counts describe key size. Verification time also depends on the
statement, proof and execution counts.

Two changes reduce work on every affected path.

- [Trie branch encoding](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/trie/align.rs#L96-L112)
  attaches the RLP header and final empty field to the outer children before
  merging. All eight branch paths save 8,592 Boolean targets and 7,824
  witness bits each, including branches with inline children. The largest
  path drops from 41,583 to 32,991 Boolean targets. Each branch itself adds
  768 I/O bits. Three more alignment offsets account for the new components.
- [Authenticated code reads](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/code.rs#L444-L479)
  select bytes and jump flags before masking the result. Each opcode fetch
  drops from 1,018 to 674 Boolean targets and from 1,944 to 1,632 witness
  bits. The most expensive JUMP and JUMPI paths each save 480 targets.
  A PUSH spanning two words gates only the needed prefix of the second word.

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

## Input sensitivity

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
cargo run --locked --release --manifest-path bitz/Cargo.toml --example mul_cost -- --zero 3 65536 65537 131072
```

The dense Mul256 case fills the upper 192 bits of the multiplier. The
lower limb stays odd so that carry propagation in the reference product
is fixed. The power-of-two padding domain is less than twice the live
count. Whole skipped groups are identities. The scratch allocation
rounds the live count to a divisor of the padded domain, so cold scratch
is at most 4 KiB times the padded count and less than 8 KiB per live
multiplication. This covers the GKR workspace alone.

### Verified standalone measurements

The runs below used four pinned physical cores on the EPYC 7443P. Each
comparison ran the earlier build, the updated build twice, then the earlier
build again, with three trials per process. A concurrent build on this
host adds noise. Treat small differences as inconclusive.

The first table measures the entire standalone prover interval after
packing. Times are the mean of the two process medians in milliseconds.
The earlier build is `96f454b0b391435af81fe8131986d1736b615336` with
the same stress driver. The updated prover is
`b91e9b19f90cca749ed06ee41ed28b60ae7ba958`.

| Instances | Uniform earlier | Uniform updated | Dense earlier | Dense updated |
| ---: | ---: | ---: | ---: | ---: |
| 4,096 | 30.81 | 25.08 | 42.09 | 40.65 |
| 4,097 | 56.71 | 46.19 | 36.71 | 30.81 |
| 65,536 | 408.46 | 238.18 | 382.63 | 282.47 |
| 131,071 | 794.53 | 450.54 | 735.47 | 529.54 |

The [portable RS64 calculation](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/src/verifier/prover/rs64.rs#L280-L332)
can fold a constant operand into the linear residual. The
[opening projections](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/src/verifier/prover/tiles/slices.rs#L81-L109)
can share work across identical blocks and skip zero blocks. Dense,
distinct inputs can lose both savings. At 131,071 instances the observed
reduction was 28.0% on dense inputs and 43.3% on uniform inputs. This
machine exercised the portable path. GFNI performance remains unmeasured.

The second table isolates Mul256. Each cell is the median of six verified
trials in milliseconds. The earlier version is
`47efc6cf837d597b279acbd1fd034d3d941a21b0`, which already initializes
scratch in parallel. The updated version includes both the
[second lookup round](bitz-compact.md) and the
[tiled subset sums](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/bitz/src/lib.rs#L120-L157).

| Products | Dense earlier | Dense updated | All zero earlier | All zero updated |
| ---: | ---: | ---: | ---: | ---: |
| 65,536 | 423.69 | 252.44 | 411.41 | 260.85 |
| 65,537 | 416.26 | 283.40 | 407.64 | 289.10 |
| 131,072 | 923.26 | 615.79 | 895.01 | 625.85 |

Adding one product above 65,536 doubled the padded domain and raised
the updated dense time by 12.3%. In an isolated comparison against the
second lookup round alone, the later batching changes saved 4.8–6.0%
on dense inputs between 65,535 and 131,072 products. All-zero batches
showed no reliable benefit from the later changes alone. A two-trial
run saw 1–2% more time on those inputs. These are sensitivity checks,
with no claim that either pattern is the slowest possible input.
