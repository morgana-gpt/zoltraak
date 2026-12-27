# What can an offset split guarantee?

For the later implementation covering all widths, see the
[uniform split measurements](rcs-uniform.md). The selective layouts
below are historical comparisons.

**Every affected invocation gets smaller. A complete proof can still cost more.**
Offset specialization replaces some runtime byte selections with checked
branch decisions. That saves Boolean constraints and committed witness words
at every offset. A wider set of paths can increase tile count, partial
batches, and the fixed cost of passing through the linear layer. A runtime
model needs prices for those costs before it can establish a time bound.

## Work independent of the offset distribution

There are two independent choices. Selecting a few widths targets
frequent opcodes. Splitting a selected width by offset reduces the work
for *every* alignment of that width. For example, the sample contains
1,142 PUSH11 and 1,316 PUSH13 successful reads. The short layouts leave
these reads unchanged. Four paths for every width save 350 Boolean
targets per PUSH11 and 382 per PUSH13. Both layouts reduce the cost of
fetching the opcode in either case. The per-call savings apply even if
these are the only two immediate widths in the block.

Here F counts fetches and Pᵢ counts successful immediate reads of PUSH i.
Fault paths and PUSH0 keep their original layouts. The four-way trial
(`short4`) saves exactly

- 190F + 190P₁ + 206P₂ Boolean targets,
- 192F + 192P₁ + 208P₂ live witness bits,
- 3F + 3P₁ + 3P₂ nominal 64-row groups, and
- 3F + 3P₁ + 4P₂ committed 64-bit words before global padding.

These identities require no assumption about the frequency of any opcode.
The fetch and PUSH paths use PC and PC + 1 respectively. The two high
bits of the byte offset choose a path, the other three control selections.
The read window and its length checks stay the same.
See [component-libraries/evm/src/code.rs:499-521](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/component-libraries/evm/src/code.rs#L499-L521)
and [component-libraries/evm/src/bytes/read.rs:54-85](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/component-libraries/evm/src/bytes/read.rs#L54-L85).
Tests check the constrained branch bits and the straddling read in
[component-libraries/evm/tests/osaka.rs:72-99](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/component-libraries/evm/tests/osaka.rs#L72-L99),
[component-libraries/evm/tests/osaka.rs:586-601](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/component-libraries/evm/tests/osaka.rs#L586-L601)
and [examples/evm_block/tests/block.rs:501-536](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/examples/evm_block/tests/block.rs#L501-L536).

The [per-width sizes](rcs-align-bounds.csv) cover fetch (width 0) and
PUSH1–32 for each layout. For each width the sizes of all generated paths
were identical. The checks compared the generated WG2 word strides and the
declared tuple widths on both sides of every channel. The other components
retain their per-call sizes. Splitting a count cannot raise the largest
component count, and fewer committed words cannot increase its padded
power of two. Proof byte length can still change in either direction.

The table gives **minimum savings per affected call**. A layout named
`allK` splits fetch and all 32 immediate widths K ways. `shortK` splits
fetch, PUSH1 and PUSH2 only. `select32` also splits PUSH4, PUSH20 and
PUSH32. The selective widths were chosen using the trace sample. Only
`short4` is the four-way implementation cited above. Other rows are
generated experiments, with their source modifications unpublished at
the time of this comparison.

| Layout | Components | Component bits | Boolean targets saved | 64-row groups saved | Committed words saved | Max extra batches | Calls sufficient for no extra batches |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| base | 1,038 | 11 | 0 | 0 | 0 | 0 | 0 |
| short4 | 1,047 | 11 | 190 | 3 | 3 | 102 | 4,609 |
| short32 | 1,131 | 11 | 243 | 4 | 4 | 1,010 | 32,641 |
| select32 | 1,224 | 11 | 243 | 4 | 4 | 2,794 | 90,113 |
| all2 | 1,071 | 11 | 127 | 2 | 2 | 802 | 55,425 |
| all4 | 1,137 | 11 | 190 | 3 | 3 | 2,278 | 101,377 |
| all8 | 1,269 | 11 | 221 | 3 | 4 | 5,018 | 218,241 |
| all16 | 1,533 | 11 | 236 | 4 | 4 | 9,858 | 319,617 |
| all32 | 2,061 | 12 | 243 | 4 | 4 | 18,562 | 598,145 |

The last two columns concern the prover's nominal 128-instance batches
per proof, before any data-dependent zero skipping. Count only calls to
the widths being split. The threshold is sufficient and can be
conservative. It places no bound on elapsed time.

## Exact batching bound for one width

For n calls split among k paths, let m = min(n,k). With batch size B,
the maximum sum of rounded-up batch counts is

**m + ⌊(n − m)/B⌋.**

Each occupied path needs a first call. Every additional batch on that
path requires B more calls. Occupying one more path never decreases the
maximum. Place one call on each of m paths and all remaining calls on
one path to attain it when n is positive. This maximization allows any
assignment of offsets. A real bytecode stream can restrict that set.

Write p and q for the old and new numbers of 64-row groups per call,
d = p − q > 0, and b = ⌈n/128⌉. For an occupied width, the increase
in nominal batches is at most (k − 1)q − db. This is largest at b = 1
and attained by k calls on distinct paths for the splits here. With
zero calls the difference is zero. For example, four fetches on distinct
paths cost 32 nominal batches in `short4`, up from 11.

For the total over M split widths, set E equal to the sum of
max(0, (k − 1)q − d), and D equal to the smallest d. There are at least
max(0, ⌈N/128⌉ − M) batches beyond the first batches of the occupied
widths for N affected calls. Each reduces the excess bound by at least D.
Thus the total increase is at most **E − D max(0, ⌈N/128⌉ − M)**.
For `short4`, E = 21 + 33 + 48 = 102, D = 3 and M = 3.
This gives the threshold 4,609 in the table.

The implementation is in [scripts/alignment_bounds.py:9-48](https://github.com/morgana-gpt/zoltraak/blob/a615be2b851e22e13cd16bfe058a2488adcf6c73/scripts/alignment_bounds.py#L9-L48).
The prover divides long columns into 4,096-instance segments before
processing 128-instance batches. Since 128 divides 4,096, the batch count
formula also covers segmented columns.
See [src/verifier/prover/layer.rs:261-282](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/src/verifier/prover/layer.rs#L261-L282)
and [src/verifier/prover/rs64.rs:308-317](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/src/verifier/prover/rs64.rs#L308-L317).

## Tile bound

For an ordinary component with w witness words and n calls, the compact
WG2 packer emits popcount(w) × popcount(n) descriptors. Both factors
come from decomposing a zero-based interval into powers of two. This
applies to the ordinary layout with tile price zero, without recursive
padding or custom Keccak lanes.
See [src/verifier/prover/pack.rs:75-82](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/src/verifier/prover/pack.rs#L75-L82),
[src/verifier/prover/pack.rs:27-37](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/src/verifier/prover/pack.rs#L27-L37),
[src/verifier/shape.rs:262-266](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/src/verifier/shape.rs#L262-L266)
and [src/verifier/prover/pack.rs:243-296](https://github.com/morgana-gpt/zoltraak/blob/f001a593f537492e4f5f929674678bd160101c4d/src/verifier/prover/pack.rs#L243-L296).

To maximize the sum of popcounts of k nonnegative integers totaling n,
fill the low bit on as many paths as parity permits. Let L be the largest
integer ≤ min(n,k) with the same parity as n. Add L to the answer, replace
n with (n − L)/2 and repeat until n reaches zero.

To see why, consider a representation with at least two fewer low bits.
Split a smallest occupied higher bit into two equal halves. If needed,
split one half repeatedly until there are two unit bits. The intermediate
positions were empty and the low position has room. This increases the
number of set bits, so a maximum must use L low bits. Higher positions
can then be assigned independently to the same k paths. Induction gives
the recurrence used in [scripts/alignment_bounds.py:17-28](https://github.com/morgana-gpt/zoltraak/blob/a615be2b851e22e13cd16bfe058a2488adcf6c73/scripts/alignment_bounds.py#L17-L28).

For the four distinct fetches above, w falls from 26 to 23. There were
three descriptors before the split. Four singleton paths now need
four each, giving 16. A drop in live words can therefore coexist with
more verifier work.

## Checking against the traces

The [offset counts](rcs-align-calls.csv) record 26,720,318 fetch and
successful PUSH calls in [15 mainnet blocks](rcs-workload.md) with
445,399,117 execution gas. The [per-block comparison](rcs-align-limits.csv)
holds the counts for each width fixed. The trace columns use observed
offsets, and the max columns maximize each quantity independently over
all offset distributions. Each row covers only fetch and the 32 PUSH
widths. The nominal counts omit zero skipping. These totals illustrate
the bound and do not enter its derivation.

| Layout | Trace batches | Max batches | Trace tiles | Max tiles |
| --- | ---: | ---: | ---: | ---: |
| base | 2,631,099 | 2,631,099 | 7,537 | 7,537 |
| short4 | 2,021,709 | 2,022,507 | 10,347 | 13,067 |
| short32 | 1,808,168 | 1,815,772 | 41,983 | 71,104 |
| all4 | 2,010,712 | 2,021,017 | 22,803 | 37,007 |
| all16 | 1,831,850 | 1,885,497 | 60,779 | 113,109 |
| all32 | 1,843,310 | 1,947,494 | 95,886 | 187,643 |

Run the calculator in [scripts/alignment_bounds.py:73-85](https://github.com/morgana-gpt/zoltraak/blob/a615be2b851e22e13cd16bfe058a2488adcf6c73/scripts/alignment_bounds.py#L73-L85)
with no arguments for the distribution-free thresholds. Its optional
33 counts are in order from fetch through PUSH32. Run the
tests in [scripts/test_alignment_bounds.py:8-82](https://github.com/morgana-gpt/zoltraak/blob/a615be2b851e22e13cd16bfe058a2488adcf6c73/scripts/test_alignment_bounds.py#L8-L82)
to compare both formulas to dynamic programming for 0–290 calls and
1–32 paths and reproduce the per-block limits.

```sh
python3 scripts/alignment_bounds.py
python3 -m unittest discover -s scripts -p 'test_alignment_bounds.py'
```
