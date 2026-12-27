# Trie branch inputs

[Component profile](../README.md) · [Totals](summary.csv) · [By block with gas](by-block.csv) · [By child count and encoded length](occupancy.csv)

In the 15 mainnet blocks, **160,026 of 277,730 branches (57.62%)** contained a hash in all 16 slots. The share ranged from 55.49% to 63.03% per block. Each such branch encoded to exactly 532 bytes, consumed four Keccak permutations and issued 32 alignment calls. These counts include both sides of the state update. A node that appears on both sides can occur twice.

| Shape | Calls | Live packs in branch assembly | Calls to alignment | Bits sent to alignment | Direct Keccak permutations |
| --- | ---: | ---: | ---: | ---: | ---: |
| 16 hashes | 160,026 | 53,448,684 | 5,120,832 | 4,618,990,464 | 640,104 |
| Hashes and empty slots | 117,701 | 36,984,407 | 3,766,432 | 3,397,321,664 | 273,930 |
| At least one inline child | 3 | 1,076 | 96 | 86,592 | 6 |
| Total | 277,730 | 90,434,167 | 8,887,360 | 8,016,398,720 | 914,040 |

Assembling full branches uses 4.70% of the program’s live Boolean packs. Their alignment requests contribute 4.47% of all bits sent across the program, and hashing these branches consumes 41.34% of all Keccak permutations. The separately counted alignment helpers across **all** branches occupy 8,887,360 more packs (0.78% of all live packs). Every call uses six Boolean cells. Together the 902-bit requests to these helpers account for 7.76% of total outgoing channel bits. These percentages have different denominators. Faster packing would still require the same hashes.

## Where the variation comes from

Each empty child encodes to one byte. A hash takes 33 bytes, including its tag. For any branch containing just these two types, let k be the total number of hashes. The list body occupies 17 + 32k bytes including its final empty field. The list header occupies two bytes for k from 2 through 7 and three bytes for k from 8 through 16. For a zero-based child index i with j hashes before it, the byte offset is the header length + i + 32j.

That formula covers 277,727 branch calls in this sample. **Three calls required an inline child**, two on block 24,628,595 (54,230,474 gas) and one on block 25,229,955 (39,102,791 gas). All three had one hash, one 31-byte inline child and 14 empty slots. Other valid inputs can have different inline children.

## The shifts inside branch assembly

The existing encoder merges adjacent groups of children. For a pair of groups of m children each, it splits the byte length of the left half into a quotient and a remainder on division by m. A sequence of masked shifts applies the remainder to the right half. The alignment helpers then handle the quotient. The remainder shifts alone account for **at least 57.30% of branch assembly packs**, or **8.23% of non-EC packs**.

| Children in each half | AND bits per branch | Whole packs before pruning per branch | Live whole packs in sample | Share of all live packs |
| --- | ---: | ---: | ---: | ---: |
| 2 | 2,120 | 32 | 8,876,293 | 0.78% |
| 4 | 4,256 | 64 | 17,332,376 | 1.53% |
| 8 | 6,392 | 99 | 25,609,958 | 2.25% |
| All | 12,768 | 195 | 51,818,627 | 4.56% |

[Shift totals](residual-totals.csv) and [per-block data](residual-shifts.csv) count the 11 masked shifts at the three levels with a nontrivial remainder. At the final merge, for example, the right half has room for eight 33-byte children and one final byte. Successive masks cover 2,120, 2,128 and 2,144 bits. This gives 6,392 AND bits. Merging single children has a zero remainder by construction.

We located those masks in all eight generated WG2 branch functions and checked all three operand positions. The count includes only complete 64-bit words belonging to one mask. The remaining 288 bits per branch share words with other data or are partial words. We excluded them from this count. Of the 51,818,627 surviving whole packs, 26,944,486 had just one stored factor and no output column. A pack count alone cannot predict the savings in proof time.

For branches with only hashes and empty children, a left half containing h hashes occupies m + 32h bytes, plus the list header if the half starts at child zero. All values of m divide 32. The remainder is therefore zero away from the first child. At the first child it equals the header length modulo m. We checked the offsets and merge remainders on all 65,519 occupancy masks with at least two hashes. An implementation using this property would still have to establish the child types and handle inline children.

## Checks and definitions

We replayed WG1 with the compact instruction ROM and compared the complete component count vector on each block with its verified proof. Unpublished local diagnostics read the 16 child lengths and the two depths from each branch input. We reconciled the counts by block and physical component with the WG2 operand data and the [component table](../components.csv). Direct branches have matching start and end depth. A wrapped branch also hashes its extension. The length-based permutation counts matched the outgoing Keccak calls in all 81 active block and branch component combinations.

- The summary and per-block files contain totals in each row. The occupancy file gives input counts, lengths and permutation counts **per call**, followed by the total calls, permutations, live packs and alignment bits for that group.
- Branch packs and witness words cover the branch component itself. Sends include its requests to the alignment helpers and Keccak. Alignment bits are a subset of those outgoing bits. The helpers' own packs and witness words are separate.
- The prover makes each pruning decision for a whole column across a component's instances. Each call is charged the number of surviving columns for its physical component in that block. Changing the mix can change which columns survive.

| Measurement | Source |
| --- | --- |
| The two sides and 16 child references | [component-libraries/evm/src/trie/mod.rs:191-222](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/mod.rs#L191-L222) |
| Branch assembly and extension | [component-libraries/evm/src/trie/mod.rs:257-286](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/mod.rs#L257-L286) |
| Child field width | [component-libraries/evm/src/trie/rlp.rs:155-170](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/rlp.rs#L155-L170) |
| List header | [component-libraries/evm/src/trie/rlp.rs:51-82](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/rlp.rs#L51-L82) |
| Alignment and list packing | [component-libraries/evm/src/trie/align.rs:92-142](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/align.rs#L92-L142) |
| Offset check | [component-libraries/evm/src/trie/align.rs:70-88](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/align.rs#L70-L88) |
| Hash input and padding | [component-libraries/evm/src/keccak/bounded.rs:44-91](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/keccak/bounded.rs#L44-L91) |
| Shift stages and widths | [component-libraries/evm/src/bytes/write.rs:4-19](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes/write.rs#L4-L19) |
| Boolean product allocation | [src/dsl/build/mod.rs:434-467](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/dsl/build/mod.rs#L434-L467) |
| Packed columns | [src/verifier/prover/layer.rs:80-101](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/layer.rs#L80-L101) |
