# XMSS and recursion checkpoint

**One fresh leaf plus one root took 872.5 ms for fixed recursion and
987.2 ms for self-recursion.** The self-recursive root proof was
37,232 bytes smaller (12.1%). See the [component profiles](#component-profiles)
and [separate walker experiments](#walker-experiments-outside-the-checkpoint).

## Benchmark

Both topologies used the same 20,800 signatures on 24 physical cores.
Each timed pair proves one fresh leaf of 1,300 signatures and one root
over that proof and 15 staged siblings. All 20 measured pairs verified.
Times include witness generation, packing and proving. Key setup and
verification are separate. All times are medians over ten trials per
topology. The paired column uses the sum within each trial. Proof bytes
cover the transcript only. The last column gives the base-two logarithm
of each padded word domain.

| Topology | Leaf ms | Root ms | Paired ms | Root verify ms | Leaf bytes | Root bytes | Leaf / root logs |
|:--|--:|--:|--:|--:|--:|--:|--:|
| Fixed | 380.3 | 490.5 | 872.5 | 41.3 | 210,233 | 308,049 | 24 / 24 |
| Self-recursive | 392.6 | 594.0 | 987.2 | 50.2 | 215,145 | 270,817 | 24 / 25 |

The fixed root packs 15,644,842 words across 648 tiles. The self-recursive
root packs 17,064,562 words across 727 tiles, exceeding 2²⁴ by 287,346
words. Both leaves fit in 2²⁴.

### Inside the fold

The root timer includes the fold. For the breakdown each process also
replays that fold nine times on its verified warmup, checks each transcript
against an ordinary proof, then reports the replay with median elapsed time.
Each cell shows the two processes in milliseconds, in run order. The
sumcheck column includes both row and column contractions. Keccak covers
the fixed round matrix and its sumcheck. Other includes preparing claims
and weights, the transcript and cleanup.

| Topology | V-SPARK products | Tensor sumcheck | Keccak | Other | Whole fold |
|:--|--:|--:|--:|--:|--:|
| Fixed | 0.34 / 0.33 | 1.49 / 1.35 | 1.79 / 1.81 | 2.14 / 2.15 | 5.76 / 5.65 |
| Self-recursive | 11.84 / 11.71 | 29.39 / 29.99 | 1.86 / 2.02 | 2.24 / 2.38 | 45.33 / 46.09 |

The gap between the two folds is about 40 ms, roughly a third of the
115 ms difference between paired medians. These fold times come from
separate replays. The largest part of the self-recursive fold is still
the dense tensor sumcheck. The column side alone takes 24.0–24.1 ms.

The fixed root folds openings of the 10-component XMSS program. The
self-recursive root folds openings of its own 94-component key. Both
combine 16 fresh tensor points and the shared neutral opening. See the
[detailed phase breakdown](recursive-dsl.md#fold-profile) and the
[earlier comparison with projected products](recursive-dsl.md#folding-with-v-spark-images).

## Component profiles

### Static sizes

Each component contributes one instance to the widths and target counts.
The V-SPARK total counts shared definitions once across the program.

| Program | Components | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops |
|:--|--:|--:|--:|--:|--:|--:|
| XMSS | 10 | 41,500 | 75,245 | 820 | 0 | 4,204 |
| Fixed root | 80 | 2,448,271 | 2,775,412 | 111,690 | 11,308 | 75,058 |
| Self-recursion | 94 | 2,889,342 | 3,995,457 | 126,281 | 12,528 | 91,713 |

### Work per execution

Active types are components called at least once.
Each width or target count below is summed after multiplication by the
component's actual call count. These totals describe the logical work
before prover packing and padding. Keccak calls are included in total
calls. Both leaf programs make 100 Keccak calls per signature.

| Execution | Active types | Calls | Witness bits | I/O bits | Boolean targets | Field targets | Keccak calls |
|:--|--:|--:|--:|--:|--:|--:|--:|
| Standalone XMSS leaf | 10 | 323,700 | 971,774,700 | 1,148,131,400 | 6,708,000 | 0 | 130,000 |
| Self-recursive leaf | 14 | 325,003 | 972,989,848 | 1,151,320,969 | 6,749,600 | 0 | 130,000 |
| Fixed root | 76 | 225,812 | 1,026,411,583 | 1,291,697,818 | 42,719,398 | 1,596,830 | 92,873 |
| Self-recursive root | 78 | 244,974 | 1,121,451,059 | 1,402,665,558 | 52,621,438 | 1,872,751 | 98,126 |

- Keccak accounts for 64% of logical witness bits in either leaf and
  42–43% in the roots. The standalone leaf's [two-level path loop](recursive-dsl.md#xmss-loop-unrolling)
  runs 19,500 times, accounting for 5,421,000 of its 6,708,000 Boolean
  targets (81%).
- The self-recursive root has 9,902,040 more Boolean targets than the
  fixed root. The child count check (`common.count`) accounts for
  6,767,424 of the difference (68%). It processes every component of
  each child, including zero counts. That gives 16 × 94 calls versus
  16 × 10. Each call also has 4,821 targets versus 3,021. See
  [src/programs/aggregate/common.rs:377-395](https://github.com/morgana-gpt/zoltraak/blob/bcfd7a5e3558eabe03fad4471c2f0539ea5d9525/src/programs/aggregate/common.rs#L377-L395).
- Both roots call `header.root` 16 times. Its static description
  grows from 2,473 to 8,737 V-SPARK operations.

These percentages and counts describe circuit size. Timing each
component would require a separate measurement.

The complete tables below list every component, including the ones with
zero calls. Jump to [XMSS](#xmss), [fixed root](#fixed-root) or
[self-recursion](#self-recursion).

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
| | **Total** | **41,500** | **75,245** | **820** | **0** | **4,204** |  |

## Fixed root

| ID | Component | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops | Root calls |
|---:|:---|---:|---:|---:|---:|---:|---:|
| 0 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 92,873 |
| 1 | `partition.row` | 704 | 4,807 | 129 | 0 | 269 | 20,800 |
| 2 | `partition.block` | 5,504 | 12,480 | 0 | 0 | 146 | 14,097 |
| 3 | `partition.last_block` | 5,504 | 11,136 | 0 | 0 | 138 | 16 |
| 4 | `fold.root` | 38,016 | 82,048 | 0 | 60 | 429 | 1 |
| 5 | `fold.child` | 23,936 | 118,912 | 129 | 0 | 505 | 16 |
| 6 | `fold.step` | 9,920 | 18,944 | 0 | 3 | 130 | 240 |
| 7 | `fold.inherited_tensor` | 21,184 | 22,208 | 0 | 33 | 220 | 16 |
| 8 | `fold.fresh_tensor` | 65,792 | 52,160 | 0 | 192 | 665 | 16 |
| 9 | `fold.inherited_keccak` | 14,912 | 15,552 | 0 | 21 | 159 | 16 |
| 10 | `fold.fresh_keccak` | 33,664 | 18,880 | 0 | 154 | 581 | 192 |
| 11 | `fold.round` | 2,944 | 4,992 | 0 | 4 | 67 | 34 |
| 12 | `child.start` | 384 | 3,620 | 0 | 0 | 33 | 16 |
| 13 | `keccak.round` | 123,831 | 56,192 | 248 | 756 | 3,106 | 192 |
| 14 | `keccak.base` | 21,147 | 20,928 | 155 | 68 | 664 | 16 |
| 15 | `sponge.open` | 128,147 | 242,432 | 8,255 | 139 | 1,979 | 16 |
| 16 | `sponge.layer` | 113,409 | 180,352 | 6,813 | 211 | 1,610 | 176 |
| 17 | `sponge.identity` | 1,600 | 3,328 | 0 | 0 | 34 | 1,600 |
| 18 | `header.root` | 9,774 | 33,111 | 3,250 | 75 | 2,473 | 16 |
| 19 | `header.descriptor` | 640 | 7,088 | 289 | 0 | 444 | 55 |
| 20 | `header.descriptor_batch` | 2,880 | 14,592 | 1,409 | 1 | 890 | 476 |
| 21 | `header.idle` | 64 | 63 | 0 | 0 | 0 | 198 |
| 22 | `header.pack` | 1,152 | 2,880 | 0 | 0 | 59 | 761 |
| 23 | `shape.population` | 428 | 1,732 | 302 | 0 | 685 | 160 |
| 24 | `shape.tile` | 2,489 | 1,920 | 1,844 | 19 | 2,949 | 3,863 |
| 25 | `tiling.root` | 768 | 3,136 | 0 | 1 | 38 | 16 |
| 26 | `tiling.query` | 22,926 | 51,712 | 737 | 120 | 3,388 | 48 |
| 27 | `tiling.chunk` | 14,158 | 16,257 | 79 | 102 | 599 | 384 |
| 28 | `tiling.tree0` | 768 | 5,184 | 129 | 1 | 370 | 3,607 |
| 29 | `tiling.tree1` | 704 | 4,608 | 129 | 1 | 376 | 1,482 |
| 30 | `tiling.tree2` | 704 | 4,608 | 129 | 1 | 381 | 1,451 |
| 31 | `tiling.tree3` | 640 | 4,032 | 129 | 1 | 373 | 3,223 |
| 32 | `tiling.tree` | 256 | 1,728 | 0 | 0 | 95 | 0 |
| 33 | `tiling.match_y` | 10,880 | 35,010 | 0 | 23 | 212 | 96 |
| 34 | `tiling.match_x` | 11,264 | 42,884 | 129 | 22 | 466 | 864 |
| 35 | `tiling.bit` | 4,224 | 14,336 | 844 | 10 | 739 | 2,279 |
| 36 | `tiling.keccak` | 10,048 | 36,224 | 2,079 | 27 | 1,002 | 1,584 |
| 37 | `merkle.base` | 21,248 | 16,320 | 0 | 69 | 365 | 1,744 |
| 38 | `merkle.extension` | 9,088 | 9,152 | 0 | 19 | 200 | 1,776 |
| 39 | `merkle.left` | 2,240 | 4,480 | 0 | 0 | 273 | 21,620 |
| 40 | `merkle.right` | 2,240 | 4,480 | 0 | 0 | 272 | 21,552 |
| 41 | `merkle.both` | 2,240 | 5,056 | 0 | 0 | 279 | 3,440 |
| 42 | `merkle.fork` | 512 | 1,728 | 0 | 0 | 147 | 0 |
| 43 | `transcript.block` | 9,803 | 7,867 | 3,539 | 49 | 1,672 | 960 |
| 44 | `transcript.draw` | 3,264 | 5,567 | 388 | 1 | 261 | 4,256 |
| 45 | `transcript.observe2_draw` | 3,392 | 6,717 | 647 | 0 | 298 | 1,312 |
| 46 | `transcript.observe4_draw` | 3,520 | 7,867 | 905 | 0 | 340 | 2,608 |
| 47 | `transcript.observe4` | 3,520 | 7,418 | 905 | 0 | 335 | 2,288 |
| 48 | `transcript.start` | 1,344 | 2,943 | 0 | 0 | 35 | 16 |
| 49 | `common.init` | 141,638 | 155,642 | 17,732 | 901 | 6,674 | 16 |
| 50 | `common.count` | 2,880 | 1,088 | 3,021 | 12 | 778 | 160 |
| 51 | `common.row` | 3,392 | 4,224 | 129 | 9 | 280 | 64 |
| 52 | `common.rows` | 29,312 | 15,744 | 2,064 | 144 | 645 | 1,296 |
| 53 | `common.layer1` | 6,908 | 12,794 | 256 | 10 | 994 | 16 |
| 54 | `common.layer2` | 18,748 | 40,629 | 256 | 19 | 1,472 | 192 |
| 55 | `common.product_active` | 1,984 | 3,707 | 0 | 5 | 81 | 2,304 |
| 56 | `common.product_inactive` | 384 | 832 | 0 | 0 | 12 | 3,456 |
| 57 | `gate.root` | 203,193 | 348,358 | 4,089 | 630 | 4,180 | 16 |
| 58 | `gate.axis` | 16,576 | 9,459 | 4,160 | 129 | 492 | 640 |
| 59 | `gate.support` | 15,104 | 5,888 | 250 | 78 | 419 | 160 |
| 60 | `gate.coordinate` | 3,968 | 2,493 | 960 | 30 | 180 | 1,392 |
| 61 | `closing.root` | 392,444 | 399,022 | 356 | 1,833 | 11,199 | 16 |
| 62 | `closing.psi` | 3,200 | 1,408 | 0 | 16 | 59 | 1,024 |
| 63 | `closing.map` | 8,192 | 2,688 | 0 | 56 | 145 | 1,024 |
| 64 | `whir.root` | 8,414 | 10,367 | 94 | 60 | 400 | 16 |
| 65 | `whir.base_level` | 80,243 | 70,826 | 8,081 | 543 | 3,637 | 16 |
| 66 | `whir.extension_level` | 114,000 | 75,477 | 23,114 | 839 | 7,421 | 64 |
| 67 | `whir.samples` | 384 | 1,344 | 0 | 0 | 19 | 80 |
| 68 | `whir.packet` | 25,263 | 6,067 | 6,782 | 184 | 4,670 | 592 |
| 69 | `whir.batch` | 11,264 | 33,665 | 0 | 0 | 69 | 80 |
| 70 | `whir.base` | 20,702 | 25,599 | 224 | 71 | 5,763 | 0 |
| 71 | `whir.base_batch` | 86,110 | 45,304 | 1,127 | 568 | 7,904 | 0 |
| 72 | `whir.wide_base` | 25,310 | 25,599 | 224 | 107 | 11,059 | 80 |
| 73 | `whir.wide_base_batch` | 122,974 | 45,304 | 1,127 | 856 | 14,961 | 208 |
| 74 | `whir.extension` | 18,270 | 25,087 | 224 | 52 | 3,930 | 144 |
| 75 | `whir.extension_batch` | 66,654 | 41,208 | 1,127 | 416 | 4,470 | 80 |
| 76 | `whir.wide_extension` | 22,878 | 25,087 | 224 | 88 | 8,351 | 64 |
| 77 | `whir.wide_extension_batch` | 103,518 | 41,208 | 1,127 | 704 | 8,956 | 80 |
| 78 | `whir.final` | 22,366 | 25,087 | 224 | 85 | 1,593 | 32 |
| 79 | `whir.final_batch` | 99,422 | 41,208 | 1,127 | 680 | 2,865 | 32 |
| | **Total** | **2,448,271** | **2,775,412** | **111,690** | **11,308** | **75,058** |  |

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
| 8 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 130,000 | 98,126 |
| 9 | `check_root` | 4,149 | 7,206 | 406 | 0 | 365 | 1,300 | 0 |
| 10 | `single` | 927 | 2,432 | 32 | 0 | 257 | 1,300 | 0 |
| 11 | `done` | 320 | 576 | 0 | 0 | 75 | 1 | 1 |
| 12 | `span` | 607 | 1,664 | 192 | 0 | 374 | 0 | 16 |
| 13 | `row` | 671 | 5,222 | 64 | 0 | 414 | 0 | 20,800 |
| 14 | `absorb` | 5,504 | 12,480 | 0 | 0 | 123 | 0 | 14,198 |
| 15 | `last_block` | 5,504 | 11,136 | 0 | 0 | 118 | 0 | 16 |
| 16 | `partition.root` | 9,472 | 19,584 | 0 | 0 | 63 | 1 | 1 |
| 17 | `partition.base` | 256 | 7,809 | 0 | 0 | 6 | 1 | 0 |
| 18 | `fold.root` | 50,496 | 108,672 | 0 | 73 | 455 | 0 | 1 |
| 19 | `fold.child` | 25,600 | 147,200 | 129 | 0 | 646 | 0 | 16 |
| 20 | `fold.step` | 11,584 | 22,272 | 0 | 3 | 135 | 0 | 240 |
| 21 | `fold.inherited_tensor` | 27,776 | 27,200 | 0 | 46 | 229 | 0 | 16 |
| 22 | `fold.fresh_tensor` | 160,896 | 113,728 | 0 | 545 | 1,054 | 0 | 16 |
| 23 | `fold.inherited_keccak` | 16,576 | 17,216 | 0 | 21 | 179 | 0 | 16 |
| 24 | `fold.fresh_keccak` | 35,328 | 20,544 | 0 | 154 | 566 | 0 | 192 |
| 25 | `fold.round` | 2,944 | 4,992 | 0 | 4 | 66 | 0 | 47 |
| 26 | `child.start` | 24,000 | 43,493 | 129 | 0 | 527 | 0 | 16 |
| 27 | `keccak.round` | 123,831 | 56,192 | 248 | 756 | 3,124 | 0 | 192 |
| 28 | `keccak.base` | 21,147 | 20,928 | 155 | 68 | 662 | 0 | 16 |
| 29 | `sponge.open` | 128,147 | 242,432 | 8,255 | 139 | 2,070 | 0 | 16 |
| 30 | `sponge.layer` | 113,409 | 180,352 | 6,813 | 211 | 1,663 | 0 | 176 |
| 31 | `sponge.identity` | 1,600 | 3,328 | 0 | 0 | 33 | 0 | 1,600 |
| 32 | `header.root` | 67,678 | 153,366 | 14,243 | 495 | 8,737 | 0 | 16 |
| 33 | `header.descriptor` | 640 | 7,088 | 289 | 0 | 444 | 0 | 55 |
| 34 | `header.descriptor_batch` | 2,880 | 14,592 | 1,409 | 1 | 888 | 0 | 439 |
| 35 | `header.idle` | 64 | 63 | 0 | 0 | 0 | 0 | 1,418 |
| 36 | `header.pack` | 1,152 | 2,880 | 0 | 0 | 55 | 0 | 723 |
| 37 | `shape.population` | 540 | 1,748 | 414 | 0 | 1,449 | 0 | 1,504 |
| 38 | `shape.tile` | 3,005 | 1,920 | 1,852 | 27 | 2,967 | 0 | 3,567 |
| 39 | `tiling.root` | 768 | 3,136 | 0 | 1 | 39 | 0 | 16 |
| 40 | `tiling.query` | 23,822 | 54,528 | 744 | 120 | 3,371 | 0 | 48 |
| 41 | `tiling.chunk` | 14,158 | 16,257 | 79 | 102 | 598 | 0 | 384 |
| 42 | `tiling.tree0` | 768 | 5,184 | 129 | 1 | 369 | 0 | 3,728 |
| 43 | `tiling.tree1` | 704 | 4,608 | 129 | 1 | 375 | 0 | 2,030 |
| 44 | `tiling.tree2` | 704 | 4,608 | 129 | 1 | 380 | 0 | 1,434 |
| 45 | `tiling.tree3` | 640 | 4,032 | 129 | 1 | 372 | 0 | 3,344 |
| 46 | `tiling.tree` | 256 | 1,728 | 0 | 0 | 95 | 0 | 0 |
| 47 | `tiling.match_y` | 10,880 | 35,010 | 0 | 23 | 213 | 0 | 96 |
| 48 | `tiling.match_x` | 13,312 | 53,124 | 129 | 30 | 504 | 0 | 864 |
| 49 | `tiling.bit` | 4,224 | 14,336 | 844 | 10 | 737 | 0 | 1,903 |
| 50 | `tiling.keccak` | 10,048 | 36,224 | 2,079 | 27 | 1,003 | 0 | 1,664 |
| 51 | `merkle.base` | 21,248 | 16,320 | 0 | 69 | 369 | 0 | 1,744 |
| 52 | `merkle.extension` | 9,088 | 9,152 | 0 | 19 | 203 | 0 | 1,776 |
| 53 | `merkle.left` | 2,240 | 4,480 | 0 | 0 | 274 | 0 | 21,517 |
| 54 | `merkle.right` | 2,240 | 4,480 | 0 | 0 | 273 | 0 | 21,546 |
| 55 | `merkle.both` | 2,240 | 5,056 | 0 | 0 | 280 | 0 | 3,440 |
| 56 | `merkle.fork` | 512 | 1,728 | 0 | 0 | 147 | 0 | 0 |
| 57 | `transcript.block` | 9,803 | 7,867 | 3,539 | 49 | 1,672 | 0 | 1,136 |
| 58 | `transcript.draw` | 3,264 | 5,567 | 388 | 1 | 261 | 0 | 6,672 |
| 59 | `transcript.observe2_draw` | 3,392 | 6,717 | 647 | 0 | 297 | 0 | 1,328 |
| 60 | `transcript.observe4_draw` | 3,520 | 7,867 | 905 | 0 | 341 | 0 | 4,256 |
| 61 | `transcript.observe4` | 3,520 | 7,418 | 905 | 0 | 336 | 0 | 2,544 |
| 62 | `transcript.start` | 1,344 | 2,943 | 0 | 0 | 35 | 0 | 16 |
| 63 | `common.init` | 198,424 | 271,722 | 18,299 | 1,055 | 8,206 | 0 | 16 |
| 64 | `common.count` | 4,416 | 1,088 | 4,821 | 20 | 894 | 0 | 1,504 |
| 65 | `common.row` | 3,520 | 4,224 | 129 | 10 | 295 | 0 | 64 |
| 66 | `common.rows` | 31,360 | 15,744 | 2,064 | 160 | 630 | 0 | 1,296 |
| 67 | `common.layer1` | 7,804 | 14,586 | 256 | 10 | 1,003 | 0 | 0 |
| 68 | `common.layer2` | 21,884 | 48,245 | 256 | 19 | 1,434 | 0 | 256 |
| 69 | `common.product_active` | 1,984 | 3,707 | 0 | 5 | 81 | 0 | 3,840 |
| 70 | `common.product_inactive` | 384 | 832 | 0 | 0 | 11 | 0 | 5,632 |
| 71 | `gate.root` | 320,569 | 1,033,862 | 4,089 | 834 | 7,968 | 0 | 16 |
| 72 | `gate.axis` | 16,576 | 9,459 | 4,160 | 129 | 489 | 0 | 784 |
| 73 | `gate.support` | 19,200 | 7,168 | 246 | 100 | 453 | 0 | 1,504 |
| 74 | `gate.coordinate` | 3,968 | 2,493 | 960 | 30 | 181 | 0 | 1,504 |
| 75 | `closing.root` | 393,340 | 401,070 | 356 | 1,833 | 11,132 | 0 | 16 |
| 76 | `closing.psi` | 3,200 | 1,408 | 0 | 16 | 59 | 0 | 1,024 |
| 77 | `closing.map` | 8,192 | 2,688 | 0 | 56 | 145 | 0 | 1,024 |
| 78 | `whir.root` | 8,414 | 10,367 | 94 | 60 | 399 | 0 | 16 |
| 79 | `whir.base_level` | 80,243 | 70,826 | 8,081 | 543 | 3,634 | 0 | 16 |
| 80 | `whir.extension_level` | 114,000 | 75,477 | 23,114 | 839 | 7,425 | 0 | 64 |
| 81 | `whir.samples` | 384 | 1,344 | 0 | 0 | 18 | 0 | 80 |
| 82 | `whir.packet` | 25,263 | 6,067 | 6,782 | 184 | 4,672 | 0 | 592 |
| 83 | `whir.batch` | 11,264 | 33,665 | 0 | 0 | 69 | 0 | 80 |
| 84 | `whir.base` | 20,702 | 25,599 | 224 | 71 | 5,762 | 0 | 0 |
| 85 | `whir.base_batch` | 86,110 | 45,304 | 1,127 | 568 | 7,903 | 0 | 0 |
| 86 | `whir.wide_base` | 25,310 | 25,599 | 224 | 107 | 11,059 | 0 | 80 |
| 87 | `whir.wide_base_batch` | 122,974 | 45,304 | 1,127 | 856 | 14,961 | 0 | 208 |
| 88 | `whir.extension` | 18,270 | 25,087 | 224 | 52 | 3,934 | 0 | 144 |
| 89 | `whir.extension_batch` | 66,654 | 41,208 | 1,127 | 416 | 4,470 | 0 | 80 |
| 90 | `whir.wide_extension` | 22,878 | 25,087 | 224 | 88 | 8,351 | 0 | 64 |
| 91 | `whir.wide_extension_batch` | 103,518 | 41,208 | 1,127 | 704 | 8,955 | 0 | 80 |
| 92 | `whir.final` | 22,366 | 25,087 | 224 | 85 | 1,595 | 0 | 32 |
| 93 | `whir.final_batch` | 99,422 | 41,208 | 1,127 | 680 | 2,865 | 0 | 32 |
| | **Total** | **2,889,342** | **3,995,457** | **126,281** | **12,528** | **91,713** |  |  |

## Walker experiments outside the checkpoint

The checkpoint timings above use the published prover. I tested the
following scheduling changes locally. The prototype code is unpublished.

In the self-recursive fold, 17 forward products already run concurrently.
Splitting the final writes across workers made that pass slower. The
published transpose computes shared images serially and distributes
the final writes. Its intermediate images had only two dependency
levels, with 45,203 and 4,352 entries respectively. Within each level,
workers can update disjoint ranges.

The table shows seven of the twelve schedules tested. Each median
covers 24 measured replays on the same 16 children, rotating the
schedules and reversing their order in the second run. The combined
column takes the median of each replay's sum.

| Local schedule | Forward ms | Transpose ms | Combined ms |
|:--|--:|--:|--:|
| Reference | 5.621 | 5.141 | 10.842 |
| Split forward output by block | 6.946 | 5.054 | 11.971 |
| Parallel transpose levels | 5.581 | 4.265 | 9.869 |
| Compact forward instructions | 4.994 | 5.224 | 10.295 |
| Parallel transpose levels, parallel initialization and fused output | 5.639 | 3.523 | 9.187 |
| Compact forward instructions and all transpose changes | 4.979 | 3.513 | 8.570 |
| Grouped forward dot products and all transpose changes | 4.891 | 3.564 | 8.508 |

Compact forward instructions plus the transpose changes reduced the
combined median by 21%. The two products together took less time than
the reference in all 24 paired replays. In the same diagnostic build the
median whole fold went from 42.22 to 39.63 ms. Grouping forward updates
by destination and reducing once per dot product gave a similar result.
These replays exclude all other root work.

The combined prototype initialized the transpose workspace in
parallel and zeroed each output block in the job that wrote it. The
forward change packed single-element updates into three 32-bit indices
and the intermediate instructions into four. All these indices fit the
measured key. Any production version would need to handle larger keys
and assess the effect of extra synchronization on smaller programs.

A separate test interleaved 193 Keccak points with 17 tensor points.
Each schedule had 48 measured replays. Sharing the forward dispatch
changed the median whole fold from 44.56 to 44.55 ms. Including the
first Keccak row contraction gave 44.30 ms. Including both first row
contractions raised it to 45.33 ms. There was no clear gain from
sharing that dispatch. Every measured prototype reproduced the ordinary
proof byte for byte and verified against the expected openings. The two
experiments used different diagnostic builds, so compare timings within
each experiment only. The published scheduling is visible in
[src/verifier/prover/fold.rs:31-38](https://github.com/morgana-gpt/zoltraak/blob/bcfd7a5e3558eabe03fad4471c2f0539ea5d9525/src/verifier/prover/fold.rs#L31-L38) and
[src/verifier/vspark/dag.rs:129-162](https://github.com/morgana-gpt/zoltraak/blob/bcfd7a5e3558eabe03fad4471c2f0539ea5d9525/src/verifier/vspark/dag.rs#L129-L162).

## Reproduction

Use the [matched benchmark commands and signer file](recursive-dsl.md#reproduction)
with 24 workers, five measured pairs per process and `RECURSION_STATS=1`.
The order was self-recursive, fixed, fixed, self-recursive. The leaf rate
was 1/4 and the root rate was 1/2. Both runs of each topology returned
identical component sizes and call counts from the verified warmup.
For timing and reporting see [examples/recursion/src/main.rs:120-152](https://github.com/morgana-gpt/zoltraak/blob/bcfd7a5e3558eabe03fad4471c2f0539ea5d9525/examples/recursion/src/main.rs#L120-L152)
and [examples/xmss/examples/root.rs:100-136](https://github.com/morgana-gpt/zoltraak/blob/bcfd7a5e3558eabe03fad4471c2f0539ea5d9525/examples/xmss/examples/root.rs#L100-L136).
The fold replay is in [examples/common/fold.rs:20-56](https://github.com/morgana-gpt/zoltraak/blob/bcfd7a5e3558eabe03fad4471c2f0539ea5d9525/examples/common/fold.rs#L20-L56).

The runners share the same [reporting interface](../../README.md#component-reports).
For the padding calculation see [src/dsl/build/sparse.rs:99-134](https://github.com/morgana-gpt/zoltraak/blob/f4cba3a9aa39d09d957dbbb10095bccd5fc0085a/src/dsl/build/sparse.rs#L99-L134)
and [src/dsl/build/vspark/lower.rs:79-94](https://github.com/morgana-gpt/zoltraak/blob/f4cba3a9aa39d09d957dbbb10095bccd5fc0085a/src/dsl/build/vspark/lower.rs#L79-L94).
