# XMSS and recursion benchmarks

**One 1,300-signature leaf and one root over 16 proofs took 858.9 ms
with a fixed root and 910.6 ms with self-recursion.** The fixed root
verifies standalone XMSS proofs. Self-recursion uses one key for leaves,
mixed nodes and roots. Both use the same R1CS prover, RS64 packing and
Keccak component.

## Benchmark

The two programs used the same 20,800 signatures and 24 physical cores.
Each trial proved a fresh first leaf and its root over that proof and
15 staged siblings. All 20 measured pairs verified. The times include
witness generation, packing and proving. Key setup and verification were
timed separately. Each column reports a median across ten trials. Paired
time takes the median of the within-trial sums. Byte counts cover proof
streams only.

| Topology | Leaf ms | Root ms | Paired ms | Root verify ms | Leaf bytes | Root bytes |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fixed | 389.6 | 467.7 | 858.9 | 40.7 | 210,233 | 302,017 |
| Self-recursive | 390.1 | 518.8 | 910.6 | 48.0 | 212,713 | 309,233 |

Both leaves and roots fit in the 2²⁴ word domain. The self-recursive root
has 694,338 words of headroom. Changes that cross this boundary can
change the WHIR schedule and proof size.

| Topology | Root packed words | Root tiles | Root Keccak calls | Paired ms by run |
| :--- | ---: | ---: | ---: | ---: |
| Fixed | 14,804,186 | 632 | 92,873 | 852.8 / 862.7 |
| Self-recursive | 16,082,878 | 728 | 98,147 | 910.1 / 911.0 |

For the self-recursive root, median witness generation took
70.8 ms, packing took 23.3 ms and proving took 424.8 ms.
These independent medians need not add to the median root time.

### Inside the fold

Each process replayed its verified warmup fold nine times, checked the
transcript against the ordinary proof byte for byte and verified the
openings. Each cell gives the two processes in run order, in milliseconds,
using the replay with median elapsed time. Tensor sumcheck includes the
row and column contractions. Keccak includes the round matrix and its
sumcheck. Other includes claim preparation, the transcript and cleanup.
Only the ordinary fold contributes to the root timings above.

| Topology | V-SPARK products | Tensor sumcheck | Keccak | Other | Whole fold |
| :--- | ---: | ---: | ---: | ---: | ---: |
| Fixed | 0.33 / 0.34 | 1.38 / 1.36 | 1.81 / 1.83 | 2.16 / 2.14 | 5.68 / 5.67 |
| Self-recursive | 6.86 / 6.76 | 26.36 / 25.95 | 1.88 / 1.79 | 2.27 / 2.24 | 37.37 / 36.74 |

The fixed root folds the XMSS key. Self-recursion folds its own larger key.
The dense tensor sumcheck is the largest part of the self-recursive fold.

### Shared implementation

The common schedule processes instance, component and row coordinates.
RS64 packs 64 adjacent Boolean rows per instance. The six low row
coordinates use the quadratic product sumcheck. Keccak retains its own
RMFE projection. See [src/verifier/prover/layer.rs:414-434](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/src/verifier/prover/layer.rs#L414-L434)
and [src/verifier/quadratic.rs:206-220](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/src/verifier/quadratic.rs#L206-L220).

Each WHIR query has an allocation scope. Normalizing each coordinate as
it is produced keeps the next multiplication on one source word.
Unused query arguments are constants. See [src/programs/aggregate/whir/query.rs:59-78](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/src/programs/aggregate/whir/query.rs#L59-L78)
and [src/programs/aggregate/whir/query.rs:89-119](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/src/programs/aggregate/whir/query.rs#L89-L119).

The count check scopes each side separately. Partial products use the
accumulator width, with zero upper bits in the field equation.
See [src/programs/aggregate/common.rs:90-112](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/src/programs/aggregate/common.rs#L90-L112) and
[src/programs/aggregate/field.rs:236-247](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/src/programs/aggregate/field.rs#L236-L247).

## Component profiles

### Static sizes

Each component contributes one instance to the widths and target counts.
The V-SPARK total counts shared definitions once across the program.

| Program | Components | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| XMSS | 10 | 41,500 | 75,245 | 820 | 0 | 4,204 |
| Fixed root | 80 | 2,085,926 | 2,796,902 | 16,325 | 9,881 | 58,967 |
| Self-recursion | 94 | 2,493,297 | 4,016,889 | 18,389 | 10,929 | 74,989 |

### Work per execution

Active types are components called at least once. Each logical width or
target count is multiplied by the actual call count before summing.
These numbers precede prover packing and padding. Total calls include
Keccak. Both leaf programs make 100 Keccak calls per signature.

| Execution | Active types | Calls | Witness bits | I/O bits | Boolean targets | Field targets | Keccak calls |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Standalone XMSS leaf | 10 | 323,700 | 971,774,700 | 1,148,131,400 | 6,708,000 | 0 | 130,000 |
| Self-recursive leaf | 14 | 325,003 | 972,989,848 | 1,151,320,969 | 6,749,600 | 0 | 130,000 |
| Fixed root | 76 | 225,812 | 971,354,858 | 1,292,234,426 | 15,406,849 | 1,405,537 | 92,873 |
| Self-recursive root | 78 | 245,016 | 1,057,892,922 | 1,403,333,814 | 18,706,901 | 1,650,849 | 98,147 |

- Self-recursion checks 16 × 94 component counts, including zero counts.
  Fixed recursion checks 16 × 10. That difference together with the
  wider per-call check explains 69% of the remaining gap in Boolean
  targets. See [src/programs/aggregate/common.rs:380-398](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/src/programs/aggregate/common.rs#L380-L398).
- The largest single description is the closing component with
  11,121 operations in self-recursion and 11,145 in fixed recursion.
  Static operation counts do not measure per-component latency.

The tables below list all 184 components of the three programs, including unused ones.
Jump to [XMSS](#xmss), [fixed root](#fixed-root) or [self-recursion](#self-recursion).

## Reading the tables

Each row gives the sizes for one instance. Witness width extends through the
last allocated witness bit. I/O sums the widths of all outgoing and incoming
tuples, including call arguments, results and tags. Each tuple ends at its
last potentially nonzero bit. The same rule applies to the Boolean and field
targets across A, B and C together. Internal zeros count, even a whole
zero word before a later live bit. A value that happens to be zero in one
execution has no effect on these sizes.

One Boolean target occupies one bit position and one field target occupies
one 128-bit position. The Keccak witness includes input, midpoint and output.
Its internal rounds are outside the ordinary Boolean and field targets.

Each binary coordinate, basis multiplier or submatrix placement counts as
one V-SPARK operation. Each component counts the definitions it uses once.
The program total counts definitions shared across components once. Other
static totals sum the component widths. In the tables below, the call
counts are listed separately from the sizes.

## XMSS

| ID | Component | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops | Leaf calls |
|---:|:---|---:|---:|---:|---:|---:|---:|
| 0 | `chain_0` | 678 | 3,238 | 0 | 0 | 214 | 8,493 |
| 1 | `chain_1` | 550 | 2,342 | 0 | 0 | 208 | 14,118 |
| 2 | `chain_2` | 422 | 1,446 | 0 | 0 | 201 | 22,985 |
| 3 | `chain_3` | 294 | 550 | 0 | 0 | 154 | 37,604 |
| 4 | `verify` | 21,919 | 39,416 | 72 | 0 | 2,448 | 1,300 |
| 5 | `chains` | 2,291 | 5,739 | 64 | 0 | 1,338 | 10,400 |
| 6 | `path` | 4,157 | 7,756 | 278 | 0 | 418 | 19,500 |
| 7 | `short_hash` | 2,240 | 4,224 | 0 | 0 | 33 | 78,000 |
| 8 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 130,000 |
| 9 | `check_root` | 4,149 | 7,206 | 406 | 0 | 362 | 1,300 |
|  | **Total** | **41,500** | **75,245** | **820** | **0** | **4,204** |  |

## Fixed root

| ID | Component | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops | Root calls |
|---:|:---|---:|---:|---:|---:|---:|---:|
| 0 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 92,873 |
| 1 | `partition.row` | 672 | 4,807 | 65 | 0 | 361 | 20,800 |
| 2 | `partition.block` | 5,504 | 12,480 | 0 | 0 | 151 | 14,097 |
| 3 | `partition.last_block` | 5,504 | 11,136 | 0 | 0 | 144 | 16 |
| 4 | `fold.root` | 38,016 | 82,048 | 0 | 38 | 419 | 1 |
| 5 | `fold.child` | 23,904 | 118,912 | 65 | 0 | 603 | 16 |
| 6 | `fold.step` | 9,920 | 18,944 | 0 | 3 | 133 | 240 |
| 7 | `fold.inherited_tensor` | 21,184 | 22,208 | 0 | 33 | 219 | 16 |
| 8 | `fold.fresh_tensor` | 65,792 | 52,160 | 0 | 192 | 662 | 16 |
| 9 | `fold.inherited_keccak` | 14,912 | 15,552 | 0 | 21 | 162 | 16 |
| 10 | `fold.fresh_keccak` | 33,664 | 18,880 | 0 | 154 | 583 | 192 |
| 11 | `fold.round` | 2,944 | 4,992 | 0 | 3 | 67 | 34 |
| 12 | `child.start` | 384 | 3,620 | 0 | 0 | 33 | 16 |
| 13 | `keccak.round` | 116,023 | 56,192 | 248 | 695 | 2,982 | 192 |
| 14 | `keccak.base` | 21,147 | 20,928 | 155 | 68 | 676 | 16 |
| 15 | `sponge.open` | 120,185 | 242,432 | 294 | 77 | 1,692 | 16 |
| 16 | `sponge.layer` | 101,737 | 180,352 | 262 | 86 | 1,344 | 176 |
| 17 | `sponge.identity` | 1,600 | 3,328 | 0 | 0 | 34 | 1,600 |
| 18 | `header.root` | 4,398 | 33,111 | 434 | 54 | 2,393 | 16 |
| 19 | `header.descriptor` | 608 | 7,088 | 225 | 0 | 569 | 55 |
| 20 | `header.descriptor_batch` | 2,848 | 14,592 | 1,345 | 1 | 1,016 | 476 |
| 21 | `header.idle` | 64 | 63 | 0 | 0 | 0 | 198 |
| 22 | `header.pack` | 1,152 | 2,880 | 0 | 0 | 62 | 761 |
| 23 | `shape.population` | 428 | 1,732 | 302 | 0 | 685 | 160 |
| 24 | `shape.tile` | 1,766 | 1,920 | 1,537 | 16 | 2,817 | 3,863 |
| 25 | `tiling.root` | 768 | 3,136 | 0 | 1 | 39 | 16 |
| 26 | `tiling.query` | 15,246 | 51,712 | 590 | 60 | 3,139 | 48 |
| 27 | `tiling.chunk` | 12,622 | 16,257 | 79 | 90 | 578 | 384 |
| 28 | `tiling.tree0` | 736 | 5,184 | 65 | 1 | 461 | 3,607 |
| 29 | `tiling.tree1` | 672 | 4,608 | 65 | 1 | 467 | 1,482 |
| 30 | `tiling.tree2` | 672 | 4,608 | 65 | 1 | 472 | 1,451 |
| 31 | `tiling.tree3` | 608 | 4,032 | 65 | 1 | 464 | 3,223 |
| 32 | `tiling.tree` | 256 | 1,728 | 0 | 0 | 95 | 0 |
| 33 | `tiling.match_y` | 10,880 | 35,010 | 0 | 23 | 217 | 96 |
| 34 | `tiling.match_x` | 11,232 | 42,884 | 65 | 22 | 559 | 864 |
| 35 | `tiling.bit` | 4,192 | 14,336 | 428 | 10 | 996 | 2,279 |
| 36 | `tiling.keccak` | 10,016 | 36,224 | 1,055 | 27 | 1,314 | 1,584 |
| 37 | `merkle.base` | 21,248 | 16,320 | 0 | 69 | 364 | 1,744 |
| 38 | `merkle.extension` | 9,088 | 9,152 | 0 | 19 | 203 | 1,776 |
| 39 | `merkle.left` | 2,240 | 4,480 | 0 | 0 | 273 | 21,620 |
| 40 | `merkle.right` | 2,240 | 4,480 | 0 | 0 | 272 | 21,552 |
| 41 | `merkle.both` | 2,240 | 5,056 | 0 | 0 | 279 | 3,440 |
| 42 | `merkle.fork` | 512 | 1,728 | 0 | 0 | 147 | 0 |
| 43 | `transcript.block` | 6,441 | 7,867 | 657 | 42 | 1,602 | 960 |
| 44 | `transcript.draw` | 2,400 | 5,567 | 65 | 1 | 349 | 4,256 |
| 45 | `transcript.observe2_draw` | 2,720 | 6,717 | 131 | 0 | 728 | 1,312 |
| 46 | `transcript.observe4_draw` | 3,040 | 7,867 | 197 | 0 | 759 | 2,608 |
| 47 | `transcript.observe4` | 3,040 | 7,418 | 197 | 0 | 722 | 2,288 |
| 48 | `transcript.start` | 1,344 | 2,943 | 0 | 0 | 35 | 16 |
| 49 | `common.init` | 102,852 | 155,642 | 260 | 613 | 5,931 | 16 |
| 50 | `common.count` | 2,080 | 1,058 | 1,101 | 12 | 697 | 160 |
| 51 | `common.row` | 3,360 | 4,224 | 65 | 9 | 423 | 64 |
| 52 | `common.rows` | 28,800 | 15,744 | 560 | 144 | 730 | 1,296 |
| 53 | `common.layer1` | 6,780 | 12,794 | 256 | 9 | 1,000 | 16 |
| 54 | `common.layer2` | 18,620 | 40,629 | 256 | 18 | 1,508 | 192 |
| 55 | `common.product_active` | 1,984 | 3,707 | 0 | 5 | 81 | 2,304 |
| 56 | `common.product_inactive` | 384 | 832 | 0 | 0 | 12 | 3,456 |
| 57 | `gate.root` | 193,465 | 348,358 | 249 | 554 | 3,995 | 16 |
| 58 | `gate.axis` | 6,592 | 9,459 | 0 | 51 | 309 | 640 |
| 59 | `gate.support` | 15,104 | 5,888 | 250 | 78 | 420 | 160 |
| 60 | `gate.coordinate` | 1,664 | 2,493 | 0 | 12 | 121 | 1,392 |
| 61 | `closing.root` | 392,316 | 399,022 | 188 | 1,832 | 11,145 | 16 |
| 62 | `closing.psi` | 3,072 | 1,408 | 0 | 15 | 55 | 1,024 |
| 63 | `closing.map` | 8,192 | 2,688 | 0 | 56 | 143 | 1,024 |
| 64 | `whir.root` | 4,574 | 10,367 | 94 | 30 | 365 | 16 |
| 65 | `whir.base_level` | 61,779 | 87,888 | 245 | 399 | 3,335 | 16 |
| 66 | `whir.extension_level` | 65,456 | 79,967 | 338 | 460 | 6,763 | 64 |
| 67 | `whir.samples` | 384 | 1,344 | 0 | 0 | 19 | 80 |
| 68 | `whir.packet` | 12,399 | 6,035 | 1,052 | 148 | 4,269 | 592 |
| 69 | `whir.batch` | 11,264 | 33,665 | 0 | 0 | 68 | 80 |
| 70 | `whir.base` | 12,414 | 25,599 | 160 | 71 | 1,614 | 0 |
| 71 | `whir.base_batch` | 62,814 | 45,304 | 391 | 568 | 2,018 | 0 |
| 72 | `whir.wide_base` | 17,022 | 25,599 | 160 | 107 | 1,990 | 80 |
| 73 | `whir.wide_base_batch` | 91,614 | 45,304 | 391 | 856 | 2,431 | 208 |
| 74 | `whir.extension` | 9,278 | 25,087 | 160 | 52 | 1,393 | 144 |
| 75 | `whir.extension_batch` | 46,686 | 41,208 | 391 | 416 | 1,807 | 80 |
| 76 | `whir.wide_extension` | 13,886 | 25,087 | 160 | 88 | 1,835 | 64 |
| 77 | `whir.wide_extension_batch` | 75,486 | 41,208 | 391 | 704 | 2,209 | 80 |
| 78 | `whir.final` | 15,870 | 25,087 | 160 | 85 | 1,366 | 32 |
| 79 | `whir.final_batch` | 76,126 | 41,208 | 391 | 680 | 1,761 | 32 |
|  | **Total** | **2,085,926** | **2,796,902** | **16,325** | **9,881** | **58,967** |  |

## Self-recursion

| ID | Component | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops | Leaf calls | Root calls |
|---:|:---|---:|---:|---:|---:|---:|---:|---:|
| 0 | `chain_0` | 678 | 3,238 | 0 | 0 | 216 | 8,493 | 0 |
| 1 | `chain_1` | 550 | 2,342 | 0 | 0 | 209 | 14,118 | 0 |
| 2 | `chain_2` | 422 | 1,446 | 0 | 0 | 201 | 22,985 | 0 |
| 3 | `chain_3` | 294 | 550 | 0 | 0 | 154 | 37,604 | 0 |
| 4 | `verify` | 21,919 | 39,416 | 72 | 0 | 2,449 | 1,300 | 0 |
| 5 | `chains` | 2,291 | 5,739 | 64 | 0 | 1,338 | 10,400 | 0 |
| 6 | `path` | 4,157 | 7,756 | 278 | 0 | 421 | 19,500 | 0 |
| 7 | `short_hash` | 2,240 | 4,224 | 0 | 0 | 36 | 78,000 | 0 |
| 8 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 130,000 | 98,147 |
| 9 | `check_root` | 4,149 | 7,206 | 406 | 0 | 365 | 1,300 | 0 |
| 10 | `single` | 927 | 2,432 | 32 | 0 | 257 | 1,300 | 0 |
| 11 | `done` | 320 | 576 | 0 | 0 | 75 | 1 | 1 |
| 12 | `span` | 607 | 1,664 | 192 | 0 | 374 | 0 | 16 |
| 13 | `row` | 671 | 5,222 | 64 | 0 | 414 | 0 | 20,800 |
| 14 | `absorb` | 5,504 | 12,480 | 0 | 0 | 127 | 0 | 14,198 |
| 15 | `last_block` | 5,504 | 11,136 | 0 | 0 | 122 | 0 | 16 |
| 16 | `partition.root` | 9,472 | 19,584 | 0 | 0 | 62 | 1 | 1 |
| 17 | `partition.base` | 256 | 7,809 | 0 | 0 | 6 | 1 | 0 |
| 18 | `fold.root` | 50,496 | 108,672 | 0 | 51 | 457 | 0 | 1 |
| 19 | `fold.child` | 25,568 | 147,200 | 65 | 0 | 750 | 0 | 16 |
| 20 | `fold.step` | 11,584 | 22,272 | 0 | 3 | 136 | 0 | 240 |
| 21 | `fold.inherited_tensor` | 27,776 | 27,200 | 0 | 46 | 229 | 0 | 16 |
| 22 | `fold.fresh_tensor` | 160,896 | 113,728 | 0 | 545 | 1,063 | 0 | 16 |
| 23 | `fold.inherited_keccak` | 16,576 | 17,216 | 0 | 21 | 178 | 0 | 16 |
| 24 | `fold.fresh_keccak` | 35,328 | 20,544 | 0 | 154 | 571 | 0 | 192 |
| 25 | `fold.round` | 2,944 | 4,992 | 0 | 3 | 66 | 0 | 47 |
| 26 | `child.start` | 24,000 | 43,493 | 129 | 0 | 523 | 0 | 16 |
| 27 | `keccak.round` | 116,023 | 56,192 | 248 | 695 | 2,987 | 0 | 192 |
| 28 | `keccak.base` | 21,147 | 20,928 | 155 | 68 | 670 | 0 | 16 |
| 29 | `sponge.open` | 120,185 | 242,432 | 294 | 77 | 1,807 | 0 | 16 |
| 30 | `sponge.layer` | 101,737 | 180,352 | 262 | 86 | 1,398 | 0 | 176 |
| 31 | `sponge.identity` | 1,600 | 3,328 | 0 | 0 | 33 | 0 | 1,600 |
| 32 | `header.root` | 30,014 | 153,334 | 611 | 306 | 7,808 | 0 | 16 |
| 33 | `header.descriptor` | 608 | 7,088 | 225 | 0 | 569 | 0 | 55 |
| 34 | `header.descriptor_batch` | 2,848 | 14,592 | 1,345 | 1 | 1,014 | 0 | 439 |
| 35 | `header.idle` | 64 | 63 | 0 | 0 | 0 | 0 | 1,418 |
| 36 | `header.pack` | 1,152 | 2,880 | 0 | 0 | 58 | 0 | 723 |
| 37 | `shape.population` | 540 | 1,748 | 414 | 0 | 1,451 | 0 | 1,504 |
| 38 | `shape.tile` | 1,766 | 1,920 | 1,541 | 20 | 2,785 | 0 | 3,567 |
| 39 | `tiling.root` | 768 | 3,136 | 0 | 1 | 39 | 0 | 16 |
| 40 | `tiling.query` | 16,142 | 54,528 | 590 | 60 | 3,153 | 0 | 48 |
| 41 | `tiling.chunk` | 12,622 | 16,257 | 79 | 90 | 573 | 0 | 384 |
| 42 | `tiling.tree0` | 736 | 5,184 | 65 | 1 | 460 | 0 | 3,728 |
| 43 | `tiling.tree1` | 672 | 4,608 | 65 | 1 | 466 | 0 | 2,030 |
| 44 | `tiling.tree2` | 672 | 4,608 | 65 | 1 | 471 | 0 | 1,434 |
| 45 | `tiling.tree3` | 608 | 4,032 | 65 | 1 | 463 | 0 | 3,344 |
| 46 | `tiling.tree` | 256 | 1,728 | 0 | 0 | 95 | 0 | 0 |
| 47 | `tiling.match_y` | 10,880 | 35,010 | 0 | 23 | 219 | 0 | 96 |
| 48 | `tiling.match_x` | 13,280 | 53,124 | 65 | 30 | 602 | 0 | 864 |
| 49 | `tiling.bit` | 4,192 | 14,336 | 428 | 10 | 997 | 0 | 1,903 |
| 50 | `tiling.keccak` | 10,016 | 36,224 | 1,055 | 27 | 1,314 | 0 | 1,664 |
| 51 | `merkle.base` | 21,248 | 16,320 | 0 | 69 | 371 | 0 | 1,744 |
| 52 | `merkle.extension` | 9,088 | 9,152 | 0 | 19 | 203 | 0 | 1,776 |
| 53 | `merkle.left` | 2,240 | 4,480 | 0 | 0 | 273 | 0 | 21,497 |
| 54 | `merkle.right` | 2,240 | 4,480 | 0 | 0 | 272 | 0 | 21,587 |
| 55 | `merkle.both` | 2,240 | 5,056 | 0 | 0 | 279 | 0 | 3,440 |
| 56 | `merkle.fork` | 512 | 1,728 | 0 | 0 | 147 | 0 | 0 |
| 57 | `transcript.block` | 6,441 | 7,867 | 657 | 42 | 1,602 | 0 | 1,136 |
| 58 | `transcript.draw` | 2,400 | 5,567 | 65 | 1 | 348 | 0 | 6,672 |
| 59 | `transcript.observe2_draw` | 2,720 | 6,717 | 131 | 0 | 727 | 0 | 1,328 |
| 60 | `transcript.observe4_draw` | 3,040 | 7,867 | 197 | 0 | 759 | 0 | 4,256 |
| 61 | `transcript.observe4` | 3,040 | 7,418 | 197 | 0 | 722 | 0 | 2,544 |
| 62 | `transcript.start` | 1,344 | 2,943 | 0 | 0 | 34 | 0 | 16 |
| 63 | `common.init` | 159,222 | 271,690 | 343 | 767 | 7,586 | 0 | 16 |
| 64 | `common.count` | 3,104 | 1,064 | 1,621 | 20 | 761 | 0 | 1,504 |
| 65 | `common.row` | 3,488 | 4,224 | 65 | 10 | 441 | 0 | 64 |
| 66 | `common.rows` | 30,848 | 15,744 | 560 | 160 | 785 | 0 | 1,296 |
| 67 | `common.layer1` | 7,676 | 14,586 | 256 | 9 | 1,002 | 0 | 0 |
| 68 | `common.layer2` | 21,756 | 48,245 | 256 | 18 | 1,438 | 0 | 256 |
| 69 | `common.product_active` | 1,984 | 3,707 | 0 | 5 | 82 | 0 | 3,840 |
| 70 | `common.product_inactive` | 384 | 832 | 0 | 0 | 11 | 0 | 5,632 |
| 71 | `gate.root` | 310,841 | 1,033,862 | 249 | 758 | 7,818 | 0 | 16 |
| 72 | `gate.axis` | 6,592 | 9,459 | 0 | 51 | 310 | 0 | 784 |
| 73 | `gate.support` | 19,200 | 7,168 | 246 | 100 | 449 | 0 | 1,504 |
| 74 | `gate.coordinate` | 1,664 | 2,493 | 0 | 12 | 121 | 0 | 1,504 |
| 75 | `closing.root` | 393,212 | 401,070 | 188 | 1,832 | 11,121 | 0 | 16 |
| 76 | `closing.psi` | 3,072 | 1,408 | 0 | 15 | 55 | 0 | 1,024 |
| 77 | `closing.map` | 8,192 | 2,688 | 0 | 56 | 143 | 0 | 1,024 |
| 78 | `whir.root` | 4,574 | 10,367 | 94 | 30 | 366 | 0 | 16 |
| 79 | `whir.base_level` | 61,779 | 87,888 | 245 | 399 | 3,330 | 0 | 16 |
| 80 | `whir.extension_level` | 65,456 | 79,967 | 338 | 460 | 6,752 | 0 | 64 |
| 81 | `whir.samples` | 384 | 1,344 | 0 | 0 | 18 | 0 | 80 |
| 82 | `whir.packet` | 12,399 | 6,035 | 1,052 | 148 | 4,270 | 0 | 592 |
| 83 | `whir.batch` | 11,264 | 33,665 | 0 | 0 | 69 | 0 | 80 |
| 84 | `whir.base` | 12,414 | 25,599 | 160 | 71 | 1,614 | 0 | 0 |
| 85 | `whir.base_batch` | 62,814 | 45,304 | 391 | 568 | 2,018 | 0 | 0 |
| 86 | `whir.wide_base` | 17,022 | 25,599 | 160 | 107 | 1,990 | 0 | 80 |
| 87 | `whir.wide_base_batch` | 91,614 | 45,304 | 391 | 856 | 2,430 | 0 | 208 |
| 88 | `whir.extension` | 9,278 | 25,087 | 160 | 52 | 1,393 | 0 | 144 |
| 89 | `whir.extension_batch` | 46,686 | 41,208 | 391 | 416 | 1,807 | 0 | 80 |
| 90 | `whir.wide_extension` | 13,886 | 25,087 | 160 | 88 | 1,835 | 0 | 64 |
| 91 | `whir.wide_extension_batch` | 75,486 | 41,208 | 391 | 704 | 2,210 | 0 | 80 |
| 92 | `whir.final` | 15,870 | 25,087 | 160 | 85 | 1,370 | 0 | 32 |
| 93 | `whir.final_batch` | 76,126 | 41,208 | 391 | 680 | 1,763 | 0 | 32 |
|  | **Total** | **2,493,297** | **4,016,889** | **18,389** | **10,929** | **74,989** |  |  |

## Reproduction

These measurements used dd4c42e04764e3a03d828cb98f1259e09a7cc113 on an AMD EPYC
7443P with cores 0–23. The leaf rate was 1/4 and the root rate was 1/2.
Use the [signer file](#signer-records) for the full workload. From the
repository root, run the following commands with SIGNERS set to its path.

```sh
export RUSTUP_TOOLCHAIN=nightly-2026-12-09
export RUSTFLAGS="-C target-cpu=native"
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export RECURSION_STATS=1
cargo xtask codegen recursion
cargo xtask codegen xmss
cargo build --locked --release --manifest-path examples/recursion/Cargo.toml
cargo build --locked --release --manifest-path examples/xmss/Cargo.toml --features xmss-root --example root

self_root() {
    taskset -c 0-23 examples/recursion/target/release/recursion 24 1300 16 5 0 0 "$SIGNERS"
}
fixed_root() {
    taskset -c 0-23 examples/xmss/target/release/examples/root 1300 24 "$SIGNERS" 5 2
}
self_root
fixed_root
fixed_root
self_root
```

Each invocation warms up once and measures five trials. All component
sizes and execution counts matched across both invocations of each runner.
The self-recursive runner's final two numbers specify the minimum leaf
and root word-domain logarithms. Zero selects the natural domain.
For timing and reporting see [examples/recursion/src/main.rs:120-152](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/examples/recursion/src/main.rs#L120-L152)
and [examples/xmss/examples/root.rs:100-136](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/examples/xmss/examples/root.rs#L100-L136).
The fold replay is in [examples/common/fold.rs:20-56](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/examples/common/fold.rs#L20-L56).

### Signer records

Each record contains a 32-byte public key, a 32-byte message and a
1,556-byte signature, with no header or length prefixes. The runners
verify each record and sort each leaf by public key and message. The
20,800-record file used here is 33,696,000 bytes with SHA-256
`e84c44e75442de85d177d97bc9b7f7f6fd64c8d8809f604df0b46c1c51947dd4`.
It is local to the benchmark machine. See [examples/xmss/src/fixture.rs:25-55](https://github.com/morgana-gpt/zoltraak/blob/dd4c42e04764e3a03d828cb98f1259e09a7cc113/examples/xmss/src/fixture.rs#L25-L55).
The [small examples](../../README.md#xmss) work without that file.
