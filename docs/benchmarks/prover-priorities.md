# Prover priorities and cost checks

The [next prover comparison](prover-workspace.md) holds this circuit fixed
and measures the smaller GKR buffer, row projections, quadratic packing
and optional scratch reuse. See the [optimized witness measurements](prover-workspace.md#optimized-witness-generation)
for current full pipeline rates. The measurements below describe the earlier pass.

## Verified block results

### Execution gas throughput

Both mainnet blocks together used **27,203,360 gas**. The updated prover
processed **3.038 million gas/s** across them. Including witness generation,
packing and verification gives an estimated **0.216 million gas/s** with
the generated witness crates compiled at optimization level 0.

| Block or vector | Gas used | Prover s, earlier → updated | Prover Mgas/s, earlier → updated | Updated pipeline s | Updated pipeline Mgas/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 3.850 → 2.982 | 2.537 → 3.276 | 41.755 | 0.234 |
| 24,697,070 | 17,435,221 | 7.825 → 5.974 | 2.228 → 2.919 | 84.331 | 0.207 |
| Mainnet total | 27,203,360 | 11.675 → 8.955 | 2.330 → 3.038 | 126.087 | 0.216 |
| vector1348 | 116,540 | 0.179 → 0.172 | 0.651 → 0.679 | 0.375 | 0.311 |
| vector1346 | 116,624 | 0.179 → 0.174 | 0.653 → 0.672 | 0.477 | 0.245 |
| vector1347 | 116,624 | 0.179 → 0.172 | 0.652 → 0.677 | 0.374 | 0.312 |
| vector0 | 26,011 | 0.181 → 0.173 | 0.143 → 0.150 | 0.377 | 0.069 |
| vector1 | 26,011 | 0.175 → 0.169 | 0.148 → 0.154 | 0.364 | 0.071 |

Mgas/s is execution gas used divided by seconds and by one million. We
decoded each RLP header, checked its hash and parent against the verified
replay, and used the header’s gasUsed field. Both mainnet blocks had a
60,000,000 gas limit. Blob gas is separate. The combined rate divides
total gas by total time and excludes the five single-transaction vectors.

The [block data](prover-blocks.csv) give gas and one witness time per
input. The pipeline estimate adds that witness time to the separate
[median packing, proving and verification times](prover-stages.csv).
It assumes a warm key, sequential stages and in-memory inputs. All rates
use unrounded times. Throughput varies with the transaction mix.

### Stage timings

Each cell shows the earlier and updated medians in seconds. The first
row measures only proving. The BitZ IOP is part of the Mul256 reduction.
The GKR and scratch intervals are nested further inside the IOP.

| Interval | 25,229,957 | 24,697,070 |
| --- | ---: | ---: |
| Prover | 3.850 → 2.982 | 7.825 → 5.974 |
| Mul256 reduction | 1.661 → 1.078 | 3.816 → 2.479 |
| BitZ IOP | 1.301 → 0.884 | 3.014 → 2.062 |
| GKR | 1.096 → 0.794 | 2.539 → 1.835 |
| Scratch | 0.181 → 0.093 | 0.436 → 0.218 |
| Common quadratic layer | 0.891 → 0.715 | 2.029 → 1.493 |
| Initial tiling | 0.275 → 0.265 | 0.273 → 0.247 |
| Commitment | 0.288 → 0.288 | 0.563 → 0.577 |
| PCS opening | 0.417 → 0.422 | 0.833 → 0.836 |
| Packing, outside prover | 0.104 → 0.104 | 0.235 → 0.238 |
| Verification, outside prover | 0.138 → 0.138 | 0.142 → 0.143 |

Prover time fell **22.6% and 23.7%** for 415,112 and 1,019,601 live
Mul256 calls. The BitZ IOP fell 32.1% and 31.6%. It still accounts for
29.6% and 34.5% of the updated prover. Including the rest of the reduction
raises those shares to 36.1% and 41.5%. The common quadratic layer
accounts for another 24.0% and 25.0%. These are the two largest
remaining stages. The five small Osaka cases saved 2.8–4.6% each.

The [individual trials](prover-stages.csv) are in seconds. Earlier prover
times spanned 3.638–3.959 s and 7.559–8.745 s.
Updated times spanned 2.902–3.213 s and 5.886–6.094 s.
Initial tiling varied across trials, especially on the smaller block.
The pinned commitment and PCS implementations are unchanged. Witness
generation took 38.5 and 78.0 seconds with the low-optimization build.
Production witness settings could materially change end-to-end latency.

We reran 25,229,957 separately after another test suite finished. The
overlapping run gave 3.808 → 3.063 seconds (19.6% saved). Only the
isolated run enters the table and cost model. A separate experiment
gathering eight columns per packing job was slower on both block layouts.
It was removed before collecting the final timings.

### Check against the seven-factor fit

The [fit data](prover-cost.csv) contain 28 standalone medians (three
trials each), the five small vectors and the two mainnet medians in
milliseconds. The model uses [seven counts](bitz-blocks.md#fit-the-local-model)
plus separate intercepts for standalone and block proofs. With both
mainnet blocks held out, the prediction errors were +20.5% and
+36.4%. Training with the other mainnet block included gave
−11.2% and +13.4%. Use the nested timers for stage shares. The
linear model misses padding and input-dependent work.

```sh
python3 scripts/fit_prover_cost.py docs/benchmarks/prover-cost.csv --offsets --holdout 25229957 --holdout 24697070
```

## Paired replay

The timed comparison holds the **updated** Osaka program fixed. The earlier
prover is from `47efc6cf837d597b279acbd1fd034d3d941a21b0`, which includes
parallel scratch initialization. The updated prover is from
`348939b742d04326ea7fbc0e11792bbdc54c755c`. This isolates prover changes.
The circuit savings are counted separately below.

A local timing harness linked both versions, built each key once per process and
checked identical program statistics. It generated each witness once per
replay. Both versions packed the same witness and verified each proof
against the expected parent and child hashes. Each input had one warm-up
per version, followed by the order A B B A B A A B, where A is the
earlier prover. The tables use the median of four measured runs per
version. Every proof, including the header and execution counts, had to
match the corresponding saved proof from an independent first replay.
Proof equality applies within this circuit revision.

The host was a 24-core AMD EPYC 7443P with 24 LeanVM workers, 12 Rayon
workers and 48 witness workers. The release builds used native CPU
instructions, 16 codegen units and no LTO. Both generated witness crates
used optimization level 0 to limit build memory. The
[prover interval](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/examples/evm_block/src/lib.rs#L123-L149)
excludes witness generation, packing, verification, key construction and
file I/O. See the [replay instructions](bitz-blocks.md#replay) for the
individual CLI runs and [input provenance](bitz-blocks.md#block-measurements).
The two mainnet blocks come from ZisK. The other cases are three unchanged
beacon-root vectors and two CLZ vectors adapted to mainnet timestamps.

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

## Work per block

The updated circuit shifts the ranking from the [older block
profile](bitz-blocks.md#block-measurements). The following shares count
logical Boolean targets on the actual paths. Time in the common quadratic
layer also depends on the contents and shape of the packed rows.

| Operation | 25,229,957 | 24,697,070 |
| --- | ---: | ---: |
| Point addition with 256-bit coordinates | 36.47% | 35.86% |
| Opcode fetch | 12.52% | 14.44% |
| Trie branch | 9.47% | 7.33% |
| PUSH | 5.33% | 6.39% |
| Code advice step | 4.51% | 2.68% |

There were 334,411 fetches and 7,691 branches on the first block,
878,378 fetches and 13,581 branches on the second. Applying just the two
per-call savings above to these counts removes 181,118,456 and 418,849,984
logical Boolean targets, respectively. This estimate holds call counts
fixed and excludes savings in other paths.

To estimate sensitivity to path choices, replace each call by the most
expensive physical path of that symbol, separately for each measure.
The bounds below include unused paths. All units are millions.

| Block | Boolean observed / bound | Witness bits observed / bound | I/O bits observed / bound |
| --- | ---: | ---: | ---: |
| 25,229,957 | 1,800 / 2,254 | 4,276 / 4,796 | 4,807 / 5,088 |
| 24,697,070 | 4,100 / 5,147 | 9,603 / 10,798 | 10,796 / 11,393 |

The bounds permit about 25–26% more Boolean work at fixed call counts.
A different mix of operations changes the counts themselves. A worst case
over all gas-valid blocks, including pathological workloads, remains open.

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

The updated Osaka program spends 3,138 Boolean targets on each complete
shift opcode path, including stack and control work. The five small vectors
in the replay execute no shifts.

| Block | SHL | SHR | SAR | All three | Share of Boolean targets |
| --- | ---: | ---: | ---: | ---: | ---: |
| 25,229,957 | 3,456 | 1,699 | 52 | 5,207 | 0.91% |
| 24,697,070 | 5,581 | 2,250 | 103 | 7,934 | 0.61% |

These are physical paths 295, 296 and 297 (zero-based) for this key only.
The [binary instruction list](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/opcodes/arithmetic.rs#L16-L28)
is split by [opcode bits](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/opcodes/mod.rs#L124-L139).
The last three successful paths select
[SHL, SHR and SAR](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/opcodes/word.rs#L119-L121).

### Checks for the proposed shift experiment

- Measure isolated cases and the opcode counts in real blocks. Include a
  shift-heavy block and a block without shifts to expose fixed overhead.
- Check counts 0, 1, 63, 64, 65, 127, 128, 191, 192, 255, 256 and 2²⁵⁶ − 1
  with both signs, one-hot boundary bits and dense operands. Validate the
  oversized result, zero for SHL and SHR and the full sign mask for SAR.
- Compare witness bits, Boolean and field targets, unique V-SPARK operations,
  verified proof time and proof size. Count all physical paths even when a
  benchmark never selects them.

The original circuit is defined in
[component-libraries/evm/src/opcodes/word.rs:125-130](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/component-libraries/evm/src/opcodes/word.rs#L125-L130)
and [component-libraries/evm/src/opcodes/word.rs:13-18](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/component-libraries/evm/src/opcodes/word.rs#L13-L18).
See the selection logic in
[src/dsl/build/helpers/shift.rs:98-121](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/src/dsl/build/helpers/shift.rs#L98-L121)
and [src/dsl/build/helpers/shift.rs:147-175](https://github.com/morgana-gpt/zoltraak/blob/96f454b0b391435af81fe8131986d1736b615336/src/dsl/build/helpers/shift.rs#L147-L175).

### Memory alignment is counted separately

The SHL, SHR and SAR counts omit byte alignment inside other opcodes.
MLOAD and MSTORE split off the low five address bits. When they are zero,
the [reader](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/bytes/read.rs#L100-L126)
and [writer](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/bytes/write.rs#L46-L83)
operate on a single word. Otherwise they use two words and select a byte
offset in [five read stages](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/bytes/read.rs#L48-L66)
or [five write stages](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/bytes/write.rs#L4-L19).

| Block | Aligned MLOAD / total | Aligned MSTORE / total | Combined aligned |
| --- | ---: | ---: | ---: |
| 25,229,957 | 5,731 / 6,318 | 7,381 / 9,368 | 83.6% |
| 24,697,070 | 9,850 / 11,018 | 13,219 / 16,389 | 84.2% |

These are successful full-word operations. The unaligned and aligned paths
are 381 and 382 for MLOAD, 385 and 386 for MSTORE on this key. The table
excludes MSTORE8 (6 and 59 calls), bulk copies and other memory users.
Relative to aligned access, an unaligned load adds 2,002 Boolean targets
and an unaligned store adds 2,873. That includes the extra RAM access and
masking. The combined difference accounts for 0.38% and 0.28% of all
Boolean targets on these blocks. An all-unaligned workload would pay
that difference on every full-word access.

One much more frequent use of byte alignment is the
[instruction fetch](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/transaction/engine.rs#L231-L240).
Its [single-byte read](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/component-libraries/evm/src/code.rs#L453-L474)
always selects a byte within a word. The five stages select 16, 8, 4, 2
and 1 bytes. At [one Boolean product per selected bit](https://github.com/morgana-gpt/zoltraak/blob/b91e9b19f90cca749ed06ee41ed28b60ae7ba958/src/dsl/build/helpers/select.rs#L58-L60),
that is 248 products per fetch. Multiplying by the fetch counts gives
an estimated 4.61% and 5.31% of block Boolean targets. This work is
already included in the fetch shares above.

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
the number of calls. It gives no bound on gas or elapsed time.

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
count. Whole skipped groups are identities. For this earlier build the scratch
allocation rounded the live count to a divisor of the padded domain.
Its request was at most 4 KiB times the padded count and less than
8 KiB per live multiplication. This covers the GKR workspace alone.
The [subsequent change](prover-workspace.md#memory-and-input-sensitivity)
halved both limits.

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
