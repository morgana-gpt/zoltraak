# XMSS and recursion component reports

Both topologies verified the same 20,800 signatures. Leaf calls cover the first
batch of 1,300 signatures. Root calls cover one proof over all 16 child proofs.
A zero means that the component was available and never called in that run.

The largest difference in component description size is `header.root`.
The fixed root uses 7,249 V-SPARK operations for this component and
self-recursion uses 110,772. Each root calls it 16 times. These are static
description sizes. Timing the check requires a separate measurement.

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
static totals sum the component widths. Call counts never multiply the sizes.

## XMSS

| ID | Component | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops | Leaf calls |
|---:|:---|---:|---:|---:|---:|---:|---:|
| 0 | `chain_0` | 678 | 3,238 | 0 | 0 | 214 | 8,493 |
| 1 | `chain_1` | 550 | 2,342 | 0 | 0 | 208 | 14,118 |
| 2 | `chain_2` | 422 | 1,446 | 0 | 0 | 201 | 22,985 |
| 3 | `chain_3` | 294 | 550 | 0 | 0 | 154 | 37,604 |
| 4 | `verify` | 26,015 | 56,472 | 200 | 0 | 4,270 | 1,300 |
| 5 | `chains` | 2,291 | 5,739 | 64 | 0 | 1,344 | 10,400 |
| 6 | `parent` | 678 | 1,446 | 128 | 0 | 275 | 41,600 |
| 7 | `short_hash` | 2,240 | 4,224 | 0 | 0 | 32 | 119,600 |
| 8 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 130,000 |
| | **Total** | **37,968** | **78,785** | **392** | **0** | **5,297** |  |

## Fixed root

| ID | Component | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops | Root calls |
|---:|:---|---:|---:|---:|---:|---:|---:|
| 0 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 93,137 |
| 1 | `partition.row` | 704 | 4,807 | 129 | 0 | 269 | 20,800 |
| 2 | `partition.block` | 5,504 | 12,480 | 0 | 0 | 146 | 14,091 |
| 3 | `partition.last_block` | 5,504 | 11,136 | 0 | 0 | 139 | 16 |
| 4 | `fold.root` | 38,976 | 84,096 | 0 | 61 | 411 | 1 |
| 5 | `fold.child` | 24,064 | 121,088 | 129 | 0 | 618 | 16 |
| 6 | `fold.step` | 10,048 | 19,200 | 0 | 3 | 125 | 240 |
| 7 | `fold.inherited_tensor` | 21,568 | 22,336 | 0 | 34 | 197 | 16 |
| 8 | `fold.fresh_tensor` | 66,688 | 52,288 | 0 | 195 | 590 | 16 |
| 9 | `fold.inherited_keccak` | 15,040 | 15,680 | 0 | 21 | 165 | 16 |
| 10 | `fold.fresh_keccak` | 33,792 | 19,008 | 0 | 154 | 472 | 192 |
| 11 | `fold.round` | 2,944 | 4,992 | 0 | 4 | 66 | 35 |
| 12 | `child.start` | 384 | 3,621 | 0 | 0 | 33 | 16 |
| 13 | `keccak.round` | 124,220 | 56,192 | 637 | 756 | 11,161 | 192 |
| 14 | `keccak.base` | 21,151 | 20,928 | 159 | 68 | 2,754 | 16 |
| 15 | `sponge.open` | 128,631 | 242,432 | 8,739 | 139 | 13,899 | 16 |
| 16 | `sponge.layer` | 113,893 | 180,352 | 7,297 | 211 | 12,581 | 176 |
| 17 | `sponge.identity` | 1,600 | 3,328 | 0 | 0 | 33 | 1,600 |
| 18 | `header.root` | 9,198 | 32,471 | 3,122 | 70 | 7,249 | 16 |
| 19 | `header.descriptor` | 640 | 7,088 | 289 | 0 | 444 | 55 |
| 20 | `header.descriptor_batch` | 2,880 | 14,592 | 1,409 | 1 | 889 | 472 |
| 21 | `header.idle` | 64 | 63 | 0 | 0 | 0 | 196 |
| 22 | `header.pack` | 1,152 | 2,880 | 0 | 0 | 58 | 757 |
| 23 | `shape.population` | 428 | 1,732 | 302 | 0 | 731 | 144 |
| 24 | `shape.tile` | 2,489 | 1,920 | 1,844 | 19 | 5,574 | 3,831 |
| 25 | `tiling.root` | 768 | 3,136 | 0 | 1 | 38 | 16 |
| 26 | `tiling.query` | 22,926 | 51,712 | 737 | 120 | 5,195 | 48 |
| 27 | `tiling.chunk` | 14,158 | 16,257 | 79 | 102 | 650 | 384 |
| 28 | `tiling.tree0` | 768 | 5,184 | 129 | 1 | 369 | 3,644 |
| 29 | `tiling.tree1` | 704 | 4,608 | 129 | 1 | 375 | 1,370 |
| 30 | `tiling.tree2` | 704 | 4,608 | 129 | 1 | 380 | 1,317 |
| 31 | `tiling.tree3` | 640 | 4,032 | 129 | 1 | 372 | 3,260 |
| 32 | `tiling.tree` | 256 | 1,728 | 0 | 0 | 95 | 0 |
| 33 | `tiling.match_y` | 10,880 | 35,010 | 0 | 23 | 212 | 96 |
| 34 | `tiling.match_x` | 11,264 | 42,884 | 129 | 22 | 466 | 864 |
| 35 | `tiling.bit` | 4,224 | 14,336 | 844 | 10 | 740 | 2,247 |
| 36 | `tiling.keccak` | 10,048 | 36,224 | 2,079 | 27 | 1,002 | 1,584 |
| 37 | `merkle.base` | 21,248 | 16,320 | 0 | 69 | 368 | 1,744 |
| 38 | `merkle.extension` | 9,088 | 9,152 | 0 | 19 | 202 | 1,776 |
| 39 | `merkle.left` | 2,240 | 4,480 | 0 | 0 | 273 | 21,509 |
| 40 | `merkle.right` | 2,240 | 4,480 | 0 | 0 | 272 | 21,644 |
| 41 | `merkle.both` | 2,240 | 5,056 | 0 | 0 | 279 | 3,440 |
| 42 | `merkle.fork` | 512 | 1,728 | 0 | 0 | 147 | 0 |
| 43 | `transcript.block` | 9,803 | 7,867 | 3,539 | 49 | 2,865 | 976 |
| 44 | `transcript.draw` | 3,264 | 5,567 | 388 | 1 | 261 | 4,304 |
| 45 | `transcript.observe2_draw` | 3,392 | 6,717 | 647 | 0 | 297 | 1,296 |
| 46 | `transcript.observe4_draw` | 3,520 | 7,867 | 905 | 0 | 340 | 2,816 |
| 47 | `transcript.observe4` | 3,520 | 7,418 | 905 | 0 | 335 | 2,320 |
| 48 | `transcript.start` | 1,344 | 2,943 | 0 | 0 | 36 | 16 |
| 49 | `common.init` | 142,022 | 157,176 | 17,736 | 901 | 8,859 | 16 |
| 50 | `common.count` | 3,264 | 1,088 | 3,471 | 14 | 809 | 144 |
| 51 | `common.row` | 3,392 | 4,224 | 129 | 9 | 281 | 64 |
| 52 | `common.rows` | 29,312 | 15,744 | 2,064 | 144 | 644 | 1,296 |
| 53 | `common.layer1` | 7,036 | 13,050 | 256 | 10 | 893 | 0 |
| 54 | `common.layer2` | 19,196 | 41,717 | 256 | 19 | 4,564 | 208 |
| 55 | `common.product_active` | 1,984 | 3,707 | 0 | 5 | 82 | 2,496 |
| 56 | `common.product_inactive` | 384 | 832 | 0 | 0 | 11 | 3,952 |
| 57 | `gate.root` | 208,221 | 346,438 | 4,679 | 658 | 16,150 | 16 |
| 58 | `gate.axis` | 16,576 | 9,459 | 4,160 | 129 | 483 | 656 |
| 59 | `gate.support` | 15,744 | 6,016 | 249 | 82 | 428 | 144 |
| 60 | `gate.coordinate` | 3,968 | 2,493 | 960 | 30 | 177 | 1,392 |
| 61 | `closing.root` | 392,444 | 399,022 | 356 | 1,833 | 18,591 | 16 |
| 62 | `closing.psi` | 3,200 | 1,408 | 0 | 16 | 59 | 1,024 |
| 63 | `closing.map` | 8,192 | 2,688 | 0 | 56 | 144 | 1,024 |
| 64 | `whir.root` | 8,414 | 10,367 | 94 | 60 | 669 | 16 |
| 65 | `whir.base_level` | 80,243 | 70,826 | 8,081 | 543 | 3,586 | 16 |
| 66 | `whir.extension_level` | 114,000 | 75,477 | 23,114 | 839 | 7,400 | 64 |
| 67 | `whir.samples` | 384 | 1,344 | 0 | 0 | 19 | 80 |
| 68 | `whir.packet` | 25,263 | 6,067 | 6,782 | 184 | 5,114 | 592 |
| 69 | `whir.batch` | 11,264 | 33,665 | 0 | 0 | 69 | 80 |
| 70 | `whir.base` | 20,702 | 25,599 | 224 | 71 | 8,332 | 0 |
| 71 | `whir.base_batch` | 86,110 | 45,304 | 1,127 | 568 | 10,481 | 0 |
| 72 | `whir.wide_base` | 25,310 | 25,599 | 224 | 107 | 20,782 | 80 |
| 73 | `whir.wide_base_batch` | 122,974 | 45,304 | 1,127 | 856 | 24,683 | 208 |
| 74 | `whir.extension` | 18,270 | 25,087 | 224 | 52 | 4,713 | 144 |
| 75 | `whir.extension_batch` | 66,654 | 41,208 | 1,127 | 416 | 5,257 | 80 |
| 76 | `whir.wide_extension` | 22,878 | 25,087 | 224 | 88 | 14,479 | 64 |
| 77 | `whir.wide_extension_batch` | 103,518 | 41,208 | 1,127 | 704 | 15,076 | 80 |
| 78 | `whir.final` | 22,366 | 25,087 | 224 | 85 | 1,530 | 32 |
| 79 | `whir.final_batch` | 99,422 | 41,208 | 1,127 | 680 | 2,806 | 32 |
| | **Total** | **2,458,820** | **2,780,851** | **113,966** | **11,342** | **154,060** |  |

## Self-recursion

| ID | Component | Witness bits | I/O bits | Boolean targets | Field targets | V-SPARK ops | Leaf calls | Root calls |
|---:|:---|---:|---:|---:|---:|---:|---:|---:|
| 0 | `chain_0` | 678 | 3,238 | 0 | 0 | 215 | 8,493 | 0 |
| 1 | `chain_1` | 550 | 2,342 | 0 | 0 | 209 | 14,118 | 0 |
| 2 | `chain_2` | 422 | 1,446 | 0 | 0 | 201 | 22,985 | 0 |
| 3 | `chain_3` | 294 | 550 | 0 | 0 | 154 | 37,604 | 0 |
| 4 | `verify` | 26,015 | 56,472 | 200 | 0 | 4,275 | 1,300 | 0 |
| 5 | `chains` | 2,291 | 5,739 | 64 | 0 | 1,344 | 10,400 | 0 |
| 6 | `parent` | 678 | 1,446 | 128 | 0 | 279 | 41,600 | 0 |
| 7 | `short_hash` | 2,240 | 4,224 | 0 | 0 | 36 | 119,600 | 0 |
| 8 | `keccak` | 4,800 | 3,328 | 0 | 0 | 51 | 130,000 | 98,226 |
| 9 | `single` | 927 | 2,432 | 32 | 0 | 257 | 1,300 | 0 |
| 10 | `done` | 320 | 576 | 0 | 0 | 75 | 1 | 1 |
| 11 | `span` | 607 | 1,664 | 192 | 0 | 374 | 0 | 16 |
| 12 | `row` | 671 | 5,222 | 64 | 0 | 413 | 0 | 20,800 |
| 13 | `absorb` | 5,504 | 12,480 | 0 | 0 | 123 | 0 | 14,199 |
| 14 | `last_block` | 5,504 | 11,136 | 0 | 0 | 118 | 0 | 16 |
| 15 | `partition.root` | 9,472 | 19,584 | 0 | 0 | 63 | 1 | 1 |
| 16 | `partition.base` | 256 | 7,809 | 0 | 0 | 6 | 1 | 0 |
| 17 | `fold.root` | 50,496 | 108,672 | 0 | 73 | 456 | 0 | 1 |
| 18 | `fold.child` | 25,600 | 147,200 | 129 | 0 | 644 | 0 | 16 |
| 19 | `fold.step` | 11,584 | 22,272 | 0 | 3 | 136 | 0 | 240 |
| 20 | `fold.inherited_tensor` | 27,776 | 27,200 | 0 | 46 | 228 | 0 | 16 |
| 21 | `fold.fresh_tensor` | 160,896 | 113,728 | 0 | 545 | 887 | 0 | 16 |
| 22 | `fold.inherited_keccak` | 16,576 | 17,216 | 0 | 21 | 178 | 0 | 16 |
| 23 | `fold.fresh_keccak` | 35,328 | 20,544 | 0 | 154 | 473 | 0 | 192 |
| 24 | `fold.round` | 2,944 | 4,992 | 0 | 4 | 66 | 0 | 47 |
| 25 | `child.start` | 24,000 | 43,493 | 129 | 0 | 526 | 0 | 16 |
| 26 | `keccak.round` | 124,220 | 56,192 | 637 | 756 | 11,151 | 0 | 192 |
| 27 | `keccak.base` | 21,151 | 20,928 | 159 | 68 | 2,753 | 0 | 16 |
| 28 | `sponge.open` | 128,631 | 242,432 | 8,739 | 139 | 14,634 | 0 | 16 |
| 29 | `sponge.layer` | 113,893 | 180,352 | 7,297 | 211 | 13,025 | 0 | 176 |
| 30 | `sponge.identity` | 1,600 | 3,328 | 0 | 0 | 33 | 0 | 1,600 |
| 31 | `header.root` | 67,102 | 152,725 | 14,115 | 490 | 110,772 | 0 | 16 |
| 32 | `header.descriptor` | 640 | 7,088 | 289 | 0 | 444 | 0 | 63 |
| 33 | `header.descriptor_batch` | 2,880 | 14,592 | 1,409 | 1 | 888 | 0 | 440 |
| 34 | `header.idle` | 64 | 63 | 0 | 0 | 0 | 0 | 1,408 |
| 35 | `header.pack` | 1,152 | 2,880 | 0 | 0 | 55 | 0 | 749 |
| 36 | `shape.population` | 540 | 1,748 | 414 | 0 | 1,610 | 0 | 1,488 |
| 37 | `shape.tile` | 3,005 | 1,920 | 1,852 | 27 | 5,633 | 0 | 3,583 |
| 38 | `tiling.root` | 768 | 3,136 | 0 | 1 | 39 | 0 | 16 |
| 39 | `tiling.query` | 23,822 | 54,528 | 744 | 120 | 5,203 | 0 | 48 |
| 40 | `tiling.chunk` | 14,158 | 16,257 | 79 | 102 | 650 | 0 | 384 |
| 41 | `tiling.tree0` | 768 | 5,184 | 129 | 1 | 369 | 0 | 3,737 |
| 42 | `tiling.tree1` | 704 | 4,608 | 129 | 1 | 375 | 0 | 1,810 |
| 43 | `tiling.tree2` | 704 | 4,608 | 129 | 1 | 380 | 0 | 1,460 |
| 44 | `tiling.tree3` | 640 | 4,032 | 129 | 1 | 372 | 0 | 3,353 |
| 45 | `tiling.tree` | 256 | 1,728 | 0 | 0 | 95 | 0 | 0 |
| 46 | `tiling.match_y` | 10,880 | 35,010 | 0 | 23 | 214 | 0 | 96 |
| 47 | `tiling.match_x` | 13,312 | 53,124 | 129 | 30 | 504 | 0 | 864 |
| 48 | `tiling.bit` | 4,224 | 14,336 | 844 | 10 | 738 | 0 | 1,887 |
| 49 | `tiling.keccak` | 10,048 | 36,224 | 2,079 | 27 | 1,003 | 0 | 1,696 |
| 50 | `merkle.base` | 21,248 | 16,320 | 0 | 69 | 367 | 0 | 1,744 |
| 51 | `merkle.extension` | 9,088 | 9,152 | 0 | 19 | 201 | 0 | 1,776 |
| 52 | `merkle.left` | 2,240 | 4,480 | 0 | 0 | 274 | 0 | 21,574 |
| 53 | `merkle.right` | 2,240 | 4,480 | 0 | 0 | 273 | 0 | 21,588 |
| 54 | `merkle.both` | 2,240 | 5,056 | 0 | 0 | 280 | 0 | 3,440 |
| 55 | `merkle.fork` | 512 | 1,728 | 0 | 0 | 147 | 0 | 0 |
| 56 | `transcript.block` | 9,803 | 7,867 | 3,539 | 49 | 2,864 | 0 | 1,136 |
| 57 | `transcript.draw` | 3,264 | 5,567 | 388 | 1 | 261 | 0 | 6,672 |
| 58 | `transcript.observe2_draw` | 3,392 | 6,717 | 647 | 0 | 297 | 0 | 1,328 |
| 59 | `transcript.observe4_draw` | 3,520 | 7,867 | 905 | 0 | 341 | 0 | 4,256 |
| 60 | `transcript.observe4` | 3,520 | 7,418 | 905 | 0 | 336 | 0 | 2,544 |
| 61 | `transcript.start` | 1,344 | 2,943 | 0 | 0 | 35 | 0 | 16 |
| 62 | `common.init` | 198,424 | 271,722 | 18,299 | 1,055 | 10,443 | 0 | 16 |
| 63 | `common.count` | 4,416 | 1,088 | 4,821 | 20 | 894 | 0 | 1,488 |
| 64 | `common.row` | 3,520 | 4,224 | 129 | 10 | 295 | 0 | 64 |
| 65 | `common.rows` | 31,360 | 15,744 | 2,064 | 160 | 630 | 0 | 1,296 |
| 66 | `common.layer1` | 7,804 | 14,586 | 256 | 10 | 871 | 0 | 0 |
| 67 | `common.layer2` | 21,884 | 48,245 | 256 | 19 | 2,243 | 0 | 256 |
| 68 | `common.product_active` | 1,984 | 3,707 | 0 | 5 | 81 | 0 | 3,840 |
| 69 | `common.product_inactive` | 384 | 832 | 0 | 0 | 11 | 0 | 5,632 |
| 70 | `gate.root` | 320,669 | 1,027,142 | 4,679 | 834 | 19,969 | 0 | 16 |
| 71 | `gate.axis` | 16,576 | 9,459 | 4,160 | 129 | 487 | 0 | 784 |
| 72 | `gate.support` | 19,200 | 7,168 | 246 | 100 | 452 | 0 | 1,488 |
| 73 | `gate.coordinate` | 3,968 | 2,493 | 960 | 30 | 177 | 0 | 1,504 |
| 74 | `closing.root` | 393,340 | 401,070 | 356 | 1,833 | 18,528 | 0 | 16 |
| 75 | `closing.psi` | 3,200 | 1,408 | 0 | 16 | 59 | 0 | 1,024 |
| 76 | `closing.map` | 8,192 | 2,688 | 0 | 56 | 144 | 0 | 1,024 |
| 77 | `whir.root` | 8,414 | 10,367 | 94 | 60 | 669 | 0 | 16 |
| 78 | `whir.base_level` | 80,243 | 70,826 | 8,081 | 543 | 3,581 | 0 | 16 |
| 79 | `whir.extension_level` | 114,000 | 75,477 | 23,114 | 839 | 7,392 | 0 | 64 |
| 80 | `whir.samples` | 384 | 1,344 | 0 | 0 | 18 | 0 | 80 |
| 81 | `whir.packet` | 25,263 | 6,067 | 6,782 | 184 | 5,114 | 0 | 592 |
| 82 | `whir.batch` | 11,264 | 33,665 | 0 | 0 | 69 | 0 | 80 |
| 83 | `whir.base` | 20,702 | 25,599 | 224 | 71 | 8,331 | 0 | 0 |
| 84 | `whir.base_batch` | 86,110 | 45,304 | 1,127 | 568 | 10,479 | 0 | 0 |
| 85 | `whir.wide_base` | 25,310 | 25,599 | 224 | 107 | 20,781 | 0 | 80 |
| 86 | `whir.wide_base_batch` | 122,974 | 45,304 | 1,127 | 856 | 24,682 | 0 | 208 |
| 87 | `whir.extension` | 18,270 | 25,087 | 224 | 52 | 4,715 | 0 | 144 |
| 88 | `whir.extension_batch` | 66,654 | 41,208 | 1,127 | 416 | 5,257 | 0 | 80 |
| 89 | `whir.wide_extension` | 22,878 | 25,087 | 224 | 88 | 14,479 | 0 | 64 |
| 90 | `whir.wide_extension_batch` | 103,518 | 41,208 | 1,127 | 704 | 15,076 | 0 | 80 |
| 91 | `whir.final` | 22,366 | 25,087 | 224 | 85 | 1,531 | 0 | 32 |
| 92 | `whir.final_batch` | 99,422 | 41,208 | 1,127 | 680 | 2,802 | 0 | 32 |
| | **Total** | **2,886,695** | **3,991,636** | **127,676** | **12,523** | **266,098** |  |  |

## Reproduction

Use the [matched benchmark commands and signer file](recursive-dsl.md#reproduction)
with 24 workers, one measured pair and `RECURSION_STATS=1`. Both runners
write tab-separated reports to standard error. The counts come from the
verified warmup. Two independent runs produced identical component reports.

The runners share the same [reporting interface](../../README.md#component-reports).
For the padding calculation see [src/dsl/build/sparse.rs:99-134](https://github.com/morgana-gpt/zoltraak/blob/f4cba3a9aa39d09d957dbbb10095bccd5fc0085a/src/dsl/build/sparse.rs#L99-L134)
and [src/dsl/build/vspark/lower.rs:79-94](https://github.com/morgana-gpt/zoltraak/blob/f4cba3a9aa39d09d957dbbb10095bccd5fc0085a/src/dsl/build/vspark/lower.rs#L79-L94).
