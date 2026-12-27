# Component work on the compact instruction ROM

[Family totals](families.csv) · [Components](components.csv) · [By block](families-by-block.csv) · [Gas and totals](blocks.csv) · [Opcodes](selected-opcodes.csv) · [Physical components](shapes.csv)

One pass over the [15 benchmark blocks](../data/inputs.csv) covers 4,532 transactions and 445,399,117 gas. The profile uses the program at `749713c174fa`. The counts describe work. [Elapsed times](../current-performance.csv) are available at the phase level.

[First-round worker timings](worker/README.md) cover 12 and 24 physical cores. Trie ranked first in non-EC worker time on all 15 blocks. The [per-block rankings](worker/leaders.csv) list the ten busiest non-EC components in each case.

The [opcode study](../opcode-gas/README.md) connects these counts to gas charges. It includes [transaction initialization](../opcode-gas/transactions.csv), [memory fee calculations](../opcode-gas/memory.csv) and [direct measurements of signed blocks](../opcode-gas/blocks.csv).

## Largest non-EC families

The first numeric column uses 629,756,964 live Boolean packs after excluding curves, signatures, pairings and BN/BLS field products. The next column uses all 1,136,481,470 live packs. Each remaining column uses the total for that metric across **all** components. The table lists selected families. The CSV includes all 16 groups.

| Family | Non-EC packs | All packs | Ordinary witness words | Sends | Sent bits | Keccak calls | Mul256 calls |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Trie | 25.1% | 13.9% | 14.6% | 7.8% | 14.9% | 67.2% | 0.0% |
| Instruction ROM and jumps | 17.0% | 9.4% | 13.0% | 35.1% | 16.1% | 0.0% | 0.0% |
| MLOAD and stores | 10.1% | 5.6% | 3.7% | 2.6% | 1.4% | 0.0% | 0.0% |
| DUP and SWAP | 9.5% | 5.3% | 6.9% | 14.0% | 7.7% | 0.0% | 0.0% |
| Binary arithmetic and logic | 8.5% | 4.7% | 4.4% | 7.3% | 4.0% | 0.0% | 0.0% |
| Code loading and raw history | 7.9% | 4.4% | 5.6% | 3.3% | 8.1% | 0.3% | 0.0% |
| Modexp | 1.7% | 0.9% | 1.9% | 1.3% | 2.6% | 0.0% | 7.9% |

- **Trie** ranks first by non-EC packs on each of the 15 blocks. Branch assembly alone uses 90,434,167 live packs in 277,730 calls. Packing the 16 child entries issues 32 alignment calls per branch, or 8,887,360 across this sample. Branches also issue 914,040 of the 1,548,237 Keccak permutations. These are direct calls. General-purpose Keccak helpers can serve multiple callers.
- **Fetch and stack** are frequent. Fetch handles 20,190,121 calls at 4.28 live packs per call. DUP and SWAP together issue 22,676,209 sends. Successful DUP uses three sends and SWAP uses five, including the continuation.
- **Memory** has 867,268 aligned accesses out of 1,004,497 MLOAD and MSTORE operations. The aligned cases account for 78.9% of the live packs for these two instructions. The family table also includes MSTORE8.
- **Shifts** account for 11.0% of binary calls and 30.7% of binary live packs. SHL, SHR and SAR each use 50 packs per call. ADD and SUB each use 14.
- **Modexp** accounts for 1,619,410 of the 1,963,758 Mul256 calls outside the two excluded groups. Four blocks account for 99.3% of those Modexp calls. The largest contributor is block 26,235,159 (57,734,946 gas), with 643,316 such calls.

The [trie branch breakdown](branch/README.md) covers child occupancy, hash counts and the masked shifts inside branch assembly. Those shifts account for at least 57.3% of branch assembly packs. The separate alignment helpers consume 0.78% of all live packs and receive 7.76% of all sent bits.

## Channel volume

The sample has 162,277,521 sends containing 103,340,391,776 bits, an average of 636.81 bits per tuple. The union of send and receive sources covers 76.67% of witness bits. This includes the dedicated Keccak and Mul256 components. The [tiling and commitment breakdown](commitment/README.md) shows how the same 137,908,086,197 source bits cover 75.03% of the WHIR input after word and lane padding.

## Reading the counts

The data use verified component counts from one proof per block. We checked the counts against the WG2 outputs and reconciled all groups against the [RCS totals](../data/rcs.csv). The 538 active physical components map to 226 active symbols. The opcode table also checks each opcode count against the execution trace on every block. The local trace and live operand diagnostics are unpublished.

- A live pack is a 64-bit Boolean group retained after pruning groups whose three operand columns are zero across all instances. `operand_words` counts the retained operand words. `mixed_products` counts packs where both inputs contain a mix of zero and one bits. It measures operand contents. It does not count CPU multiplications.
- `witness_words` covers ordinary WG2 witness rows. `witness_bits` and `all_witness_words` include the dedicated Keccak and Mul256 components. `channel_bits` counts each distinct witness source position used on either side of a channel once per invocation. `channel_words` counts words containing at least one such source. `send_tuple_bits` includes the entire declared outgoing tuple, including tags.
- Keccak and Mul256 counts go to their direct senders. The 3,328-bit and 1,152-bit tuples each have a unique receiver type in this program. The 902-bit tuple identifies branch alignment. Each count agrees with the corresponding receive count on every block. Dedicated ports retain their own witness and receive counts.
- The instruction group combines fetch, PUSH, jumps, JUMPDEST and instruction closures. The code group covers raw images, loading and closure. General-purpose transactions, hashing, copies and arithmetic stay with the executing component even when an EC caller uses them. The EC exclusion is a component classification.
- The per-block CSV includes each block's gas. Percentages in totals use pooled counts across blocks. Minimum, median and maximum shares use the 15 individual block percentages, including zero on blocks with no calls.

## Measurement sources

| Operation | Published source |
| --- | --- |
| Branch assembly | [component-libraries/evm/src/trie/mod.rs:257-266](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/mod.rs#L257-L266) |
| Branch alignment | [component-libraries/evm/src/trie/align.rs:90-142](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/align.rs#L90-L142) |
| Node hashing | [component-libraries/evm/src/trie/rlp.rs:142-153](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/rlp.rs#L142-L153) |
| DUP and SWAP | [component-libraries/evm/src/opcodes/mod.rs:219-241](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/opcodes/mod.rs#L219-L241) |
| Binary opcode selection | [component-libraries/evm/src/opcodes/arithmetic.rs:16-29](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/opcodes/arithmetic.rs#L16-L29) |
| Shift dispatch | [component-libraries/evm/src/opcodes/word.rs:92-123](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/opcodes/word.rs#L92-L123) |
| Memory read alignment | [component-libraries/evm/src/bytes/read.rs:99-127](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes/read.rs#L99-L127) |
| Memory write alignment | [component-libraries/evm/src/bytes/write.rs:46-70](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes/write.rs#L46-L70) |
| WG2 widths | [src/dsl/build/wg2.rs:13-33](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/dsl/build/wg2.rs#L13-L33) |
| Channel sources | [src/verifier/stats/channels.rs:10-26](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/stats/channels.rs#L10-L26) |
| Operand packing | [src/verifier/prover/layer.rs:80-101](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/layer.rs#L80-L101) |
| Boolean pruning | [src/verifier/prover/layer.rs:200-223](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/layer.rs#L200-L223) |
