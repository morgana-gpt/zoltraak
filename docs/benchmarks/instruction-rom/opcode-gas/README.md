# Opcode cost per gas on Osaka blocks

[Seven-page PDF](opcode-gas.pdf) · [Popular opcodes first](opcodes.csv) · [Transaction setup](transactions.csv) · [Cost ranking](ranking.csv) · [Paths and gas tiers](variants.csv) · [Precompiles](precompiles.csv) · [Whole blocks](blocks.csv) · [Matched pairs](pairs.csv)

**Seconds per million gas** measures the time assigned to an operation divided by its gross gas charge in millions. Lower is faster. It is numerically equal to microseconds per visit divided by gas per visit. The prover column excludes witness generation and packing. The witness + proof column includes both. All timings stop before verification.

## Most frequent instructions

The [15 mainnet inputs](../data/inputs.csv) contain 4,532 transactions, 445,399,117 gas and 21,673,457 opcode visits. The 20 most frequent instructions account for 81.74% of visits. The table uses the execution mix across all blocks, including blocks of different sizes. We price each unit of work at the rates of three mainnet blocks near 12 MGas.

| Opcode | Visits | Gas per visit | Prover s/MGas | Witness + proof s/MGas | µs per visit |
| --- | ---: | ---: | ---: | ---: | ---: |
| PUSH1 | 2,192,544 | 3.000 | 0.166 | 0.218 | 0.653 |
| PUSH2 | 2,168,440 | 3.000 | 0.163 | 0.212 | 0.637 |
| JUMPDEST | 1,580,960 | 1.000 | 0.032 | 0.061 | 0.061 |
| POP | 1,301,108 | 2.000 | 0.277 | 0.395 | 0.789 |
| SWAP1 | 1,151,156 | 3.000 | 0.343 | 0.437 | 1.311 |
| JUMP | 1,017,999 | 8.000 | 0.078 | 0.109 | 0.868 |
| DUP2 | 1,011,119 | 3.000 | 0.239 | 0.322 | 0.967 |
| JUMPI | 974,765 | 10.000 | 0.086 | 0.112 | 1.123 |
| ADD | 955,095 | 3.000 | 0.325 | 0.418 | 1.253 |
| DUP3 | 731,387 | 3.000 | 0.238 | 0.321 | 0.963 |
| DUP1 | 708,139 | 3.000 | 0.242 | 0.327 | 0.981 |
| SWAP2 | 596,342 | 3.000 | 0.343 | 0.437 | 1.312 |
| MSTORE | 561,232 | 5.424 | 0.453 | 0.529 | 2.868 |
| AND | 509,995 | 3.000 | 0.325 | 0.418 | 1.255 |
| ISZERO | 504,525 | 3.000 | 0.268 | 0.355 | 1.065 |
| MLOAD | 443,265 | 3.008 | 0.812 | 0.949 | 2.856 |
| DUP4 | 396,545 | 3.000 | 0.243 | 0.327 | 0.982 |
| SUB | 318,118 | 3.000 | 0.328 | 0.422 | 1.267 |
| EQ | 301,144 | 3.000 | 0.317 | 0.407 | 1.220 |
| PUSH0 | 292,058 | 2.000 | 0.265 | 0.380 | 0.760 |

MLOAD and MSTORE cost about **2.86 µs per visit** on average. MSTORE spends more gas because it expands memory more often. Among instructions with at least 100,000 visits, CALLDATALOAD has the highest estimated witness and proof cost per gas at **1.461 s/MGas**. The corresponding rates for SHL and SHR are 0.791 and 0.782.

### Cost per gas and total time

The [cost ranking](ranking.csv) covers 144 mainnet opcodes with usable per-gas rates. The list below includes the six highest rates among the 34 with at least 95,310 nonfault executions, the number observed for MUL. This filter makes the comparison with 0x02 easy to read. For the full list, including less frequent operations, use the CSV.

| Opcode | Nonfault visits | s/MGas of opcode gas | Share of all time |
| --- | ---: | ---: | ---: |
| CALLDATALOAD | 139,459 | 1.461 | 0.62% |
| MLOAD | 443,265 | 0.949 | 1.29% |
| SHL | 200,190 | 0.791 | 0.48% |
| SHR | 122,270 | 0.782 | 0.29% |
| MUL | 95,310 | 0.531 | 0.26% |
| MSTORE | 561,232 | 0.529 | 1.64% |

MUL ranks 27th by time per gas across all 144. Its rate is close to MSTORE’s, and the difference is small compared with the uncertainty in the model. The mix changes the priorities. **SLOAD contributes 6.07% of total modeled time**, the largest share of any opcode here, despite a rate of 0.075 s/MGas. A cold SLOAD consumes much more gas than an arithmetic instruction.

## Which quantity to use

| Question | Data | Denominator |
| --- | --- | --- |
| What is the cost of this opcode in the mainnet mix? | [Opcode estimates](opcodes.csv), sorted by visits | Total nonfault charges for that opcode |
| How much do alignment, expansion, branch direction and storage history matter? | [Path estimates](variants.csv) | Charges for the named path |
| How much does a particular signed workload cost? | [Whole-block measurements](blocks.csv), [raw timers](data/trials.csv) | Header gas, including intrinsic gas and refunds |
| What changes when one operation replaces another? | [Matched block differences](pairs.csv) | Number of changed events per block |
| How much does it cost to start a transaction? | [Setup estimates](transactions.csv), [intrinsic charges](data/intrinsic.csv) | Regular intrinsic gas for the setup rate. All block gas for its contribution to the block |
| How do payments and sustained PUSH or MUL loops compare? | [PUSH and payments](push-payments.csv), [MUL](dense-mul.csv) | Whole signed block gas |
| What is the cost of the precompile itself? | [Evaluation estimates](precompiles.csv) | Precompile charge, with caller gas excluded |

The estimates are pooled ratios. A block with twice the number of occurrences carries twice as many visits in the calculation. Cost per gas weights by the gas spent on those visits. The time per visit uses the number of nonfault visits. **Do not invert the opcode estimates to predict block throughput.** Shared work is substantial, especially signature checks, code loading and the account trie.

Signed transaction initialization accounts for **39.13% of all modeled time**. Opcode handlers and their assigned storage work account for 33.40%, precompiles 13.50%, code work 6.03% and account authentication 5.51%. The [coverage table](data/coverage.csv) reconciles the balance, including settlement, destination launch, exits, workers, faults and unmatched storage.

## Transaction initialization

[Stage costs](transactions.csv) · [By block](data/init-by-block.csv) · [Detailed counts](data/init-phases.csv) · [RLP helpers](data/rlp.csv) · [All Mul256 calls](data/mul256.csv) · [Transfer controls](transfers.csv)

**Curve addition and scalar multiplication alone take an estimated 97.55% of initialization time.** The range is 97.17% to 98.19% across these 15 blocks. The full recovery routines, including public-key hashing, take 97.91%. The percentages refer to the time from entry of each signed transaction until dispatch to its destination. They exclude code loading, destination launch, execution, settlement and receipts.

| Stage | Prover µs per tx | Witness + proof µs per tx | Setup share | Mul256 calls |
| --- | ---: | ---: | ---: | ---: |
| Sender recovery | 7,312.54 | 8,005.30 | 94.17% | 14,501,042 |
| Authorization recovery | 290.21 | 317.71 | 3.74% | 575,670 |
| Signing hashes | 65.80 | 75.97 | 0.89% | 0 |
| RLP parsing | 36.19 | 44.01 | 0.52% | 0 |
| Gas, fees, buffers and other | 48.76 | 57.74 | 0.68% | 18,128 |
| Signed initialization | 7,753.49 | 8,500.73 | 100.00% | 15,094,840 |

The table divides by all 4,532 signed transactions. Each has one sender recovery, and there are **180 additional authorization recoveries**. Counts follow the nested calls during the signed entry, including when a previous transaction’s continuation starts the next one. That boundary matched the signed call and creation counts on every block.

- Of 20,430,618 Mul256 calls, 15,094,840 belong to initialization. Sender recovery uses 14,501,042 and authorization recovery uses 575,670. Admission uses four more per transaction for fees, or 18,128 total. The narrower curve subtrees contain 15,029,592, which is 99.57% of initialization’s multiplications. A further 1,992,058 come from ECRECOVER inside contract execution.
- RLP parsing takes **44.01 µs per transaction** across the envelope, access lists and authorization entries. The estimate rises to 47.81 µs with outer envelope checks. Counting every RLP helper invoked during initialization instead gives 78.12 µs. That alternative includes byte windows used for signing hashes and intrinsic gas, so adding it to those stages would double count work.
- The `phase` rows in the [setup table](transactions.csv) sum to signed initialization. The `summary` rows overlap. `separate` rows identify destination launch, residual block work and the parts of code loading directly nested in initialization or launch. Setup’s **0.0865 s/MGas** divides by the full 445.40 MGas, including later execution. The [coverage table](data/coverage.csv) counts each resource once.

### Which gas goes in the denominator?

The same 38.525 seconds of modeled witness and proof time give three different answers. The [input breakdown](data/intrinsic.csv) decodes each signed transaction in the block RLP.

| Gas basis | Gas | Prover s/MGas | Witness + proof s/MGas |
| --- | ---: | ---: | ---: |
| Regular intrinsic gas | 122,366,464 | 0.2872 | 0.3148 |
| Full gas used by the blocks | 445,399,117 | 0.0789 | 0.0865 |
| Only the base 21,000 per transaction | 95,172,000 | 0.3692 | 0.4048 |

For an opcode comparison use **0.315 s/MGas**. The regular intrinsic charge adds 13.875 MGas for input data, 8.755 MGas for access lists, 4.500 MGas for authorizations and 0.065 MGas for creation to the base. These charges precede execution and refunds. The calldata floor sets a separate minimum for the transaction as a whole. It can overlap with execution gas, so we list the floor separately.

### Signed payments without contract execution

These independent controls reuse one funded sender and one funded recipient with no code. The block still executes its system calls. The numbers below include receipts, payment, state authentication, signature checks and fixed block work. The data-bearing case hits the Osaka calldata gas floor. It changes both the number of transactions and the number of input bytes.

| Transaction | Count | Gas per tx | Setup estimate ms/tx | Full block ms/tx | Full block s/MGas |
| --- | ---: | ---: | ---: | ---: | ---: |
| Legacy, no data | 571 | 21,000 | 7.701 | 7.848 | 0.374 |
| Type 2, no data | 571 | 21,000 | 7.712 | 7.858 | 0.374 |
| Type 2, 128 nonzero bytes | 459 | 26,120 | 8.181 | 8.360 | 0.320 |

For the component counts and timings see the [per-control setup estimates](data/transfer-phases.csv) and [transfer trial times](data/transfer-trials.csv). The measured time per transaction includes the rest of its block. Differences between controls also include changes to signing, block size and gas accounting. The estimated setup column uses each control’s own measured phase rates. The transfer CSV also reports the mainnet-calibrated estimate. For example, the latter predicts 8.214 ms for a full type 2 payment versus 7.858 ms measured here.

### Trading PUSH loops for payments at constant gas

Every block in this [series](push-payments.csv) consumes **11.991 MGas**. In the mixed cases one call repeatedly executes a balanced PUSH and POP loop, followed by payments to a funded account without code. Every additional payment removes six iterations of 3,500 gas each. The five PUSH1 cases have identical contract code and initial state. The final block repeats the plain type 2 payment control. It has no contract. All cases use one funded sender.

| Loop | Plain payments | Payload pairs | Prover s/MGas | Witness + proof s/MGas | MGas/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| PUSH1 + POP | 0 | 2,366,640 | 0.169 | 0.233 | 4.28 |
| PUSH1 + POP | 142 | 1,777,056 | 0.209 | 0.291 | 3.44 |
| PUSH1 + POP | 285 | 1,183,320 | 0.260 | 0.324 | 3.09 |
| PUSH1 + POP | 428 | 589,584 | 0.310 | 0.353 | 2.83 |
| PUSH1 + POP | 569 | 4,152 | 0.345 | 0.373 | 2.68 |
| PUSH0 + POP | 0 | 2,958,300 | 0.213 | 0.298 | 3.36 |
| PUSH2 + POP | 0 | 2,366,640 | 0.169 | 0.236 | 4.24 |
| PUSH32 + POP | 0 | 2,366,640 | 0.173 | 0.246 | 4.06 |
| Payments only | 571 | 0 | 0.345 | 0.373 | 2.68 |

The payment-only block costs **1.60×** the time of the single PUSH1 loop per gas. The primary 120-transaction PUSH1 control measured 0.288 s/MGas. Its 1,892,760 PUSH1 and POP pairs cost 9.464 MGas, the base fees cost 2.520 MGas and the remaining loop work cost 0.014 MGas. Reusing one short program also changes code loading and account work, so the difference between those two PUSH1 controls cannot be attributed entirely to signing.

[Paired differences](data/push-payments-changes.csv) · [Operation counts and costs](data/push-payments-work.csv) · [Measured trials](data/push-payments-trials.csv)

## Direct measurements

We timed 79 independently signed Osaka workloads between 11.965 and 12.054 MGas, plus the 15 mainnet blocks. Of the 70 most frequent opcode bytes, 68 have dedicated workloads. The other two are POP and RETURN. RETURN has no base charge. POP is exercised in the stack pairs. The [fixture metadata](data/workloads.csv) counts payload events separately from helper instructions. The full target visit count includes setup and loop instructions when they use the target opcode.

- Each control block includes the signature checks, transactions, helper operations, storage and block processing required to prove it. The memory growth case uses 240 transactions. The other 78 primary controls use 120. The number of deployed test contracts is distinct from the number of signed calls.
- Each process used one key, a fresh witness and fresh prover buffers for each block. After one warm-up per input it measured two passes. Its partner process reversed the inputs. All 564 primary proofs verified, including 188 warm-ups. All 376 measured proofs matched the warm-up bytes. Warm-ups matched across processes and mainnet proofs matched the earlier compact-ROM reference files.
- One AMD EPYC 7443P ran the prover on 12 physical cores with 12 witness workers. Input decoding, key setup, file I/O, proof serialization and verification are outside the reported interval. [Process metadata](data/runs.csv) records the binary, allocator, CPU count, memory use and UTC start times. The default-allocator pilot and interrupted attempts contributed no timings.
- The four additional studies contain 23 workloads, including deliberate repeats of the ADD, SHL and plain payment references. The same protocol adds 138 verified proofs for a total of 702, of which 468 are timed. There are 114 distinct block inputs in all. These supplementary runs are outside the calibration and error tables. Their [run details](data/additional-runs.csv) and [full timers](data/additional-timers.csv) use the same fields as the primary measurements.
- [Paired changes](pairs.csv) compare loops of the same length, event count, gas and transaction count. The difference is alternative minus reference, in microseconds per payload event. For each pair, the two runs share a process and a pass. The minimum and maximum are the extremes of the four differences. This measures the change in a complete proof, including any change in layout and memory traffic.

| Change | Events | Prover µs | Witness + proof µs | Min µs | Max µs | Model µs |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| MLOAD aligned to crossing | 1,182,660 | 0.493 | 0.612 | 0.585 | 0.642 | 0.759 |
| MSTORE aligned to crossing | 1,051,440 | 0.483 | 0.667 | 0.652 | 0.688 | 1.152 |
| ADD to SHL | 1,577,040 | 0.904 | 0.985 | 0.957 | 1.012 | 1.126 |
| ADD to SHR | 1,577,040 | 0.903 | 0.986 | 0.955 | 1.009 | 1.126 |
| MUL to DIV | 727,980 | 0.110 | 0.153 | 0.016 | 0.243 | 0.308 |
| ISZERO to SWAP1 | 3,154,080 | 0.169 | 0.193 | 0.184 | 0.214 | 0.253 |

[Phase differences](data/pair-phases.csv) show where the change occurs. The nine rows marked `total` sum to the full difference. The additional rows marked `remaining_prover` subdivide that one bucket. For ADD to SHL, commitment and opening together add 0.546 µs per event, and the Boolean phases add 0.311 µs. Across those two endpoints the difference averages 36 witness words and 39 live Boolean packs per substitution.

### How much does the witness table size matter?

These [seven mixtures](data/shift-sweep.csv) keep 1,577,040 ADD or SHL operations, 120 signed transactions and 11,999,340 gas. Each new selection of SHL sites contains the last. The endpoints reproduce the ADD and SHL inputs byte for byte in a separate [series of trials](data/shift-trials.csv).

| SHL share | Witness words | Address bits | Committed lanes | Commitment ms | Opening ms | Witness + proof ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0.00% | 131,839,592 | 27 | 63 | 603.0 | 590.4 | 3648.8 |
| 4.00% | 134,110,688 | 27 | 64 | 609.9 | 607.7 | 3786.1 |
| 5.00% | 134,678,192 | 28 | 33 | 853.1 | 943.3 | 4413.9 |
| 25.00% | 146,032,952 | 28 | 35 | 858.4 | 974.9 | 4559.6 |
| 50.00% | 160,226,276 | 28 | 39 | 863.7 | 997.2 | 4764.0 |
| 75.00% | 174,419,672 | 28 | 42 | 1052.0 | 1048.5 | 5171.7 |
| 100.00% | 188,613,032 | 28 | 45 | 1064.5 | 1018.9 | 5236.9 |

Moving from 4% to 5% SHL crosses the 134,217,728-word boundary. The mean increase is **628 ms** for 15,764 replacements, with 579 ms in commitment and opening. The four increases range from 563 to 699 ms. Once both inputs use 28 address bits, moving from 5% to 100% adds 823 ms for 1,498,190 replacements, or 0.549 µs each. This difference includes changes in the number of committed lanes.

The unpruned witness increases by exactly 36 words per replacement. Pruning also depends on the other operations. The all-ADD workload retains 11 Boolean packs per ADD, while each mixed block keeps 14 per ADD and 50 per SHL. The zero and full SHL endpoints alone would miss this effect.

### Opcode 0x02 in a sustained multiplication loop

The primary [MUL workload](blocks.csv) uses 727,980 multiplications with two PUSH1 operands and POP. Its 4.266 s over 11.998 MGas includes all 120 signed transactions. A [second study](dense-mul.csv) uses one transaction and one DUP2 per MUL. The initial accumulator and multiplier are full-width odd integers. The product stays odd after each multiplication. The ADD and POP controls replace only the opcode inside each loop, adjusting the transaction gas limit for the changed charges.

| Loop | Events | Charged gas | Prover s/MGas | Witness + proof s/MGas | MGas/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| DUP2 + MUL | 1,492,500 | 11,994,006 | 0.323 | 0.391 | 2.56 |
| DUP2 + ADD | 1,492,500 | 9,009,006 | 0.246 | 0.323 | 3.09 |
| DUP2 + POP | 1,492,500 | 7,516,506 | 0.229 | 0.305 | 3.28 |
| PUSH0 + MUL | 1,705,500 | 11,992,506 | 0.386 | 0.458 | 2.18 |

Across four paired comparisons, changing ADD to MUL costs **1.191 µs more** per changed operation. The additional Mul256 reduction time is 0.993 µs per event. Against POP, the full difference is 1.609 µs. These changes include the induced effects on the rest of the proof. Each MUL in the loop invokes Mul256 once. The opcode itself consumes 62.22% of block gas in the DUP2 case. The PUSH0 case increases the event count, uses a zero input and crosses the 27-bit witness table boundary. Its higher rate does not isolate the effect of zero inputs.

[Matched changes](data/dense-mul-changes.csv) · [Operation counts and costs](data/dense-mul-work.csv) · [Measured trials](data/dense-mul-trials.csv)

## Mainnet weights and validation

We used the three mainnet blocks in the 9–17 MGas range to set the nine time weights. They average 13.005 MGas. We retained all 15 blocks when estimating the distribution of execution paths. All controls and the 12 other mainnet blocks were excluded from the fit. Workload design used the mainnet trace, so the check measures transfer of time weights to different blocks with known work counts.

| Block | Gas | Prover s/MGas | Witness + proof s/MGas | MGas/s |
| --- | ---: | ---: | ---: | ---: |
| 25,229,957 | 9,768,139 | 0.183 | 0.211 | 4.739 |
| 24,628,608 | 12,907,474 | 0.176 | 0.202 | 4.954 |
| 24,626,900 | 16,338,083 | 0.194 | 0.223 | 4.487 |

Together these three blocks took 8.308 s for 39.014 MGas, or **4.70 MGas/s**.

| Validation set | Median absolute prover error | Median absolute witness + proof error | Largest witness + proof error | Case |
| --- | ---: | ---: | ---: | ---: |
| 12 other mainnet blocks | 3.38% | 2.33% | 11.67% | 24697070 |
| 79 synthetic blocks | 5.83% | 6.12% | 15.08% | eq |

Read the [per-block predictions](data/checks.csv) as checks of total cost. They cannot establish an error bar for an individual opcode. In particular, the 12 MGas controls concentrate work in a few rows and repeat a small set of paths. The distribution of work across cores, padding and sharing across instructions can differ from a normal block. Small measured differences can change sign.

Two alternate allocations help separate the effect of the execution mix from the effect of the time weights.

- [Block-specific estimates](data/block-specific.csv) use each mainnet block’s own timer per unit of work. Adding the shared groups in the [coverage table](data/coverage.csv) reconciles these allocations to the measured witness and proof times.
- [Control targets](data/control-targets.csv) show the named opcode’s work inside each synthetic block. Two columns reprice the control and the mainnet mix under the same weights. The other estimates use the control block’s own phase rates. Only the [blocks table](blocks.csv) reports directly measured times for entire cases.

## Counting instruction work

We used an offline observer on a separate replay, outside the timing process. Its temporary instrumentation has no published source. The [aggregate inputs](data/attribution.csv), [time weights](data/weights.csv) and [timings](data/trials.csv) allow independent recalculation from those counts. The timed Rust program and fixture generator are linked below.

1. Follow each instruction from fetch to dispatch. Assign its synchronous calls, attributable queued copies and the instruction ROM close on first use. Keep transaction work, unassigned workers, frame exits, code deployment and loading, and account authentication in separate groups. Each component instance has one owner before storage allocation.
2. Track remaining gas at consecutive fetches in the same transaction and frame, or at frame exit. Subtract the metered execution of child frames, including precompile evaluation, from the parent. The denominator is gross gas before transaction refunds. This leaves CALL and CREATE with their own direct handling, and can make their rates quite small. Their children, code loading and state work remain visible elsewhere.
3. Count one JUMPDEST at each taken branch, even when the jump handles it directly. That destination receives one gas and its first-use ROM close. Jump checking stays with JUMP or JUMPI. Sequential destinations pay for their own fetch. Of 1,580,960 visits, 1,483,336 took the combined path. This is why an all-sequential control differs so much from the mainnet estimate.
4. Match opcode bytes against the sealed code at the program counter. There were 20,190,121 fetches and 1,483,336 additional jump destinations. Per-byte totals matched the independent counts on each block. The replay matched every proof’s component counts across 1,088 component types.
5. Preserve the 28 fault visits for frequency and reconciliation, and exclude them from both sides of normal rates. INVALID occurred only on faults. STOP, RETURN and REVERT have no base charge. The latter two consumed 30 and 33 gas in total through expansion. Their time per visit is more useful, so their per-gas columns are blank.

The 148 opcode bytes seen on mainnet include INVALID. GASLIMIT and CALLCODE have synthetic-only rows at the end. The CALLCODE case calls an empty address with no value or child execution. Transaction signature checks remain separate from ECRECOVER invocations. The [precompile table](precompiles.csv) lists nine observed types by invocation count, followed by nine synthetic-only types by address. The latter come from a 24,922-call mixed control, with no requested output copy. A one-term MSM, one pairing pair, 12 BLAKE2F rounds or 64 bytes of RIPEMD160 input is one specific workload. Costs can depend on input length, values and call context. The five POINT_EVALUATION calls and single P256VERIFY call provide particularly little information about other inputs.

## Path distributions

- **Memory.** Aligned MLOAD accounts for 91.56% of reads and aligned MSTORE for 82.21% of writes. Growth occurred on 0.26% of reads and 41.01% of writes. The flat controls pre-expand two words. Separate pairs change the offset from zero to one. The growing store case follows the observed alignment rates conditional on growth and approximates the expansion charge with one- and two-word steps.
- **Calldata.** Of 139,459 CALLDATALOAD visits, 117,705 read two backing words, 21,693 read one, and 61 started outside the view. The populated control uses 64 bytes of transaction input. It reproduces the three read shapes, with one-word reads at the tail. The empty control isolates the outside path.
- **Storage.** First and repeat refer to the first matching access in the block. Cold and warm refer to the transaction access list. A cold read can be a repeat at block level. Of 90,759 successful reads, 35,184 cost 2,100 gas and 55,575 cost 100 gas. The SLOAD control uses 35 cold and 55 warm reads in each transaction. The SSTORE control distributes writes across the six observed charges and uses SLOAD to warm keys where needed. It models gross charges and does not attempt to match every refund or rollback.
- **Branching and immediates.** The conditional jump body follows the observed 47.74% taken rate. PUSH distinguishes first and repeated fetches. Most loops alternate four and five iterations. Long immediates need more repetitions to stay inside the code limit. Instruction frequency on mainnet determines the reported mix.

Each storage traversal, including its nested hashes, is divided over authenticated keys of the same owner and storage domain. We matched 28,448 of 28,449 authenticated slots and all 116,575 successful accesses. The primary estimate spreads a key’s share over all its accesses within the block. The alternate charges it to its first access. This changes which opcode pays for a slot that is read before a write.

| Operation | Nonfault visits | Direct s/MGas | Equal sharing s/MGas | First access s/MGas |
| --- | ---: | ---: | ---: | ---: |
| SLOAD | 90,759 | 0.0022 | 0.0752 | 0.0950 |
| SSTORE | 25,816 | 0.0010 | 0.0164 | 0.0041 |

All three storage columns include witness generation and proof. Direct covers only the opcode’s own work.

### The cost of checking for memory expansion

The trace shows the same successful handler with or without growth at a given alignment. The range check computes a new word count and evaluates both the old and new fee. Each fee uses one 21-bit square. The two products account for **1,764 Boolean targets** and **1,808 witness bits** including slot padding, even if the old and new extents are equal.

| Opcode | Alignment | No growth | Growth | Raw targets | Squares, raw | Squares, live | Full fees, live |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| MLOAD | aligned | 405,773 | 87 | 4,221 | 41.79% | 45.88% | 52.56% |
| MLOAD | cross-word | 36,356 | 1,049 | 6,223 | 28.35% | 30.04% | 34.43% |
| MSTORE | aligned | 292,956 | 168,452 | 3,844 | 45.89% | 50.88% | 58.30% |
| MSTORE | cross-word | 38,103 | 61,721 | 6,717 | 26.26% | 27.74% | 31.79% |

All percentages use the opcode handler’s own Boolean cells. The square columns count both multiplications. The full fee column also includes the other arithmetic inside the two fee evaluations. Address and range checks, comparison of the extents, charging the fee and actual memory access are outside the numerator. The [handler counts](memory.csv) exclude the separate instruction fetch, initial ROM close and transaction work.

- Weighted by live Boolean cells, the squares account for 43.93% of MLOAD and 44.32% of MSTORE. Both fee evaluations together take 50.33% and 50.77% respectively.
- On the 773,188 accesses without growth, the squares occupy 1.93% of the whole program’s live Boolean cells. The fee computations including those squares occupy 2.21%. These [program shares](data/memory-share.csv) measure the size of the work. A specialized path would still have to constrain the range. The percentages do not predict elapsed-time savings.
- For each block and handler, a separate replay collected the 64-bit groups where any Boolean operand was nonzero on any instance. We checked the live counts against the original measurements and intersected the retained groups with the two helper scopes. The [physical layout](data/memory-layout.csv) records disjoint bit ranges starting at zero. The [per-block table](data/memory-groups.csv) gives live group indices and the flat and growth counts. Intersect the group ranges with the square ranges, multiply the retained bit count by instances and divide by all live cells in the handler. This handles a group shared by more than one helper. One group’s retention is a property of the entire block.
- Counting every use of the memory fee helper, including calls, copies and hashing, gives 2.98% of live Boolean cells for the squares and 3.42% for the complete fee evaluations. The [opcode totals](data/fees-by-opcode.csv) and [physical components](data/fees-by-component.csv) include all paths, including faults. The narrower table above covers successful loads and full-word stores.


## Recalculate the estimates

The [weights](data/weights.csv) give nanoseconds per unit. For each phase we divide the sum of the three calibration blocks’ mean milliseconds by their total resource count and multiply by 1,000,000. The weights are accounting assumptions for a batched prover. They do not measure the latency of an isolated component.

| Time assigned | Unit used to divide the time |
| --- | --- |
| Boolean preparation, projection, rounds and normalization | Live Boolean packs measured after pruning |
| Full Mul256 reduction, including the inner BitZ proof | Mul256 calls |
| Keccak prefix and base, less nested common work | Keccak permutations |
| Upper product tree and product rounds | Send and receive slots |
| Product preparation, less the upper product tree | Sum of each tuple’s width rounded up to 64-bit words |
| Remaining prover, including tiling, commitment and opening | Witness words, rounded within component rows |
| Witness generation outside the independent writer | Component instances |
| Writer allocation and output | Estimated words touched by the writer |
| Packing and statement setup | Witness words |

Each component’s live packs are distributed uniformly among its instances in that block. Writer words approximate the output footprint with witness words excluding the 25-word Keccak checkpoint, three words per raw Boolean pack, and the word-rounded widths of each side of the channel for ordinary components. Phase totals partition the proof interval. Nested spans in the raw file overlap.

For the [attribution data](data/attribution.csv) use the following steps.

1. Filter by instruction name and source. Numeric sample IDs identify mainnet blocks. The three named control samples only fill gaps. Drop `fault` rows from normal rates.
2. Sum `direct` and `storage_equal` rows. For the alternate use `direct` and `storage_first`. Never add both storage allocations. Direct rows carry the visits and gas. Fractions in the work counts reflect shared authentication and average pruning within a component.
3. Multiply each resource column by its phase weight and sum the nanoseconds. The witness word count feeds two disjoint phases. The first six phases in the table above give prover time. All nine give witness and proof time.
4. Divide by 1,000 to convert nanoseconds to microseconds, then by visits for µs per visit or by gas for s/MGas. Use the summed charges before division. The CSV files retain extra digits for recalculation. The estimates have substantially less precision.

**Worked example.** ADD received 1,196.27 ms across 955,095 nonfault executions. Those visits spent 2,865,285 gas. The result is 1.253 µs per ADD and 0.418 s/MGas.

The `earlier_scale_s_per_mgas` column repeats the same mix using the pooled time weights from the [prior 12-core measurements](../data/current-trials.csv). It contains no pilot runs. Mainnet time shares use the entire modeled time, including shared work. In the [checks file](data/checks.csv), signed error is the predicted time divided by measured time, minus one, expressed as a percentage.

## Repeating the controls

Use the repository at the published fixture revision, Rust nightly 2026-12-09 and a CPU that supports the optimized backend. The benchmark uses the same Rust sources for the prover and program as the [compact ROM report](../README.md). The generator adds an independent example. The [input manifest](data/inputs.csv) gives block, witness and reference proof hashes. Large inputs, generated witnesses, binaries and proofs are excluded from this report.

| Scope | Published source |
| --- | --- |
| Fixture recipes and path selection | [examples/evm_block/examples/opcode_cases.rs:49-266](https://github.com/morgana-gpt/zoltraak/blob/07368aa3da098437f6dd459e09297111afa54ced/examples/evm_block/examples/opcode_cases.rs#L49-L266) |
| Storage and expanding memory | [examples/evm_block/examples/opcode_cases.rs:274-389](https://github.com/morgana-gpt/zoltraak/blob/07368aa3da098437f6dd459e09297111afa54ced/examples/evm_block/examples/opcode_cases.rs#L274-L389) |
| Mixed precompiles and empty calls | [examples/evm_block/examples/opcode_cases.rs:393-538](https://github.com/morgana-gpt/zoltraak/blob/07368aa3da098437f6dd459e09297111afa54ced/examples/evm_block/examples/opcode_cases.rs#L393-L538) |
| Input generation and signatures | [examples/evm_block/examples/opcode_cases.rs:636-771](https://github.com/morgana-gpt/zoltraak/blob/07368aa3da098437f6dd459e09297111afa54ced/examples/evm_block/examples/opcode_cases.rs#L636-L771) |
| Case invariants | [examples/evm_block/examples/opcode_cases.rs:773-851](https://github.com/morgana-gpt/zoltraak/blob/07368aa3da098437f6dd459e09297111afa54ced/examples/evm_block/examples/opcode_cases.rs#L773-L851) |
| ADD and SHL selection | [examples/evm_block/examples/opcode_cases.rs:170-178](https://github.com/morgana-gpt/zoltraak/blob/bf385b28da495616a1993126673f0bb1e12bcaa9/examples/evm_block/examples/opcode_cases.rs#L170-L178) |
| Plain transfer gas | [examples/evm_block/examples/opcode_cases.rs:554-573](https://github.com/morgana-gpt/zoltraak/blob/bf385b28da495616a1993126673f0bb1e12bcaa9/examples/evm_block/examples/opcode_cases.rs#L554-L573) |
| Supplementary workloads | [examples/evm_block/examples/opcode_cases.rs:798-810](https://github.com/morgana-gpt/zoltraak/blob/bf385b28da495616a1993126673f0bb1e12bcaa9/examples/evm_block/examples/opcode_cases.rs#L798-L810) |
| Fixed-gas PUSH and payment mixtures | [examples/evm_block/examples/opcode_cases.rs:572-631](https://github.com/morgana-gpt/zoltraak/blob/9a9d06c076c743e18ee6b0a66dc68ccfbef97609/examples/evm_block/examples/opcode_cases.rs#L572-L631) |
| DUP2 and PUSH0 multiplication loops | [examples/evm_block/examples/opcode_cases.rs:633-666](https://github.com/morgana-gpt/zoltraak/blob/9a9d06c076c743e18ee6b0a66dc68ccfbef97609/examples/evm_block/examples/opcode_cases.rs#L633-L666) |
| Loop and payment allocation | [examples/evm_block/examples/opcode_cases.rs:788-810](https://github.com/morgana-gpt/zoltraak/blob/9a9d06c076c743e18ee6b0a66dc68ccfbef97609/examples/evm_block/examples/opcode_cases.rs#L788-L810) |
| All fixture modes | [examples/evm_block/examples/opcode_cases.rs:927-946](https://github.com/morgana-gpt/zoltraak/blob/9a9d06c076c743e18ee6b0a66dc68ccfbef97609/examples/evm_block/examples/opcode_cases.rs#L927-L946) |
| Matched loop and gas invariants | [examples/evm_block/examples/opcode_cases.rs:1047-1093](https://github.com/morgana-gpt/zoltraak/blob/9a9d06c076c743e18ee6b0a66dc68ccfbef97609/examples/evm_block/examples/opcode_cases.rs#L1047-L1093) |
| Memory fee ownership and physical placement | [examples/evm_block/examples/memory_fees.rs:18-81](https://github.com/morgana-gpt/zoltraak/blob/6e92a09c21fb1f160fdc3ba207da71a83d615d22/examples/evm_block/examples/memory_fees.rs#L18-L81) |
| Live groups and helper cells | [examples/evm_block/examples/memory_fees.rs:94-112](https://github.com/morgana-gpt/zoltraak/blob/6e92a09c21fb1f160fdc3ba207da71a83d615d22/examples/evm_block/examples/memory_fees.rs#L94-L112) |
| Replay and case order | [examples/evm_block/examples/memory_fees.rs:114-169](https://github.com/morgana-gpt/zoltraak/blob/6e92a09c21fb1f160fdc3ba207da71a83d615d22/examples/evm_block/examples/memory_fees.rs#L114-L169) |
| Memory accounting checks | [examples/evm_block/examples/memory_fees.rs:171-206](https://github.com/morgana-gpt/zoltraak/blob/6e92a09c21fb1f160fdc3ba207da71a83d615d22/examples/evm_block/examples/memory_fees.rs#L171-L206) |
| Build features | [examples/evm_block/Cargo.toml:30-37](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/Cargo.toml#L30-L37) |
| Phase boundaries | [examples/evm_block/examples/prove_cost.rs:1-23](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/examples/prove_cost.rs#L1-L23) |
| Trial order and reference checks | [examples/evm_block/examples/prove_cost.rs:124-180](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/examples/prove_cost.rs#L124-L180) |
| Proof timing and verification | [examples/evm_block/src/lib.rs:278-330](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/src/lib.rs#L278-L330) |
| Table size and packing | [src/verifier/prover/pack.rs:289-304](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/pack.rs#L289-L304) |
| Prover phases and lane count | [src/verifier/prover/mod.rs:160-234](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/verifier/prover/mod.rs#L160-L234) |
| Signed entry and call to transaction execution | [component-libraries/evm/src/block/runner.rs:278-299](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/block/runner.rs#L278-L299) |
| Setup and handoff to the destination | [component-libraries/evm/src/transaction/engine.rs:144-186](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/engine.rs#L144-L186) |
| Envelope decode and signing hash | [component-libraries/evm/src/transaction/envelope.rs:119-275](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/envelope.rs#L119-L275) |
| Fees and admission | [component-libraries/evm/src/transaction/admission.rs:29-100](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/admission.rs#L29-L100) |
| Authorization recoveries | [component-libraries/evm/src/transaction/authorization.rs:67-110](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/authorization.rs#L67-L110) |
| Recovery and public-key hashing | [component-libraries/evm/src/precompile/signature.rs:164-212](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/precompile/signature.rs#L164-L212) |
| RLP windows and field parsing | [component-libraries/evm/src/transaction/rlp.rs:115-219](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/rlp.rs#L115-L219) |
| Calldata and intrinsic gas | [component-libraries/evm/src/transaction/intrinsic.rs:20-80](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/intrinsic.rs#L20-L80) |
| Access list charges | [component-libraries/evm/src/transaction/intrinsic.rs:157-188](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/intrinsic.rs#L157-L188) |
| Authorization charges | [component-libraries/evm/src/transaction/authorization.rs:46-56](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/transaction/authorization.rs#L46-L56) |
| Frame identity and gas | [component-libraries/evm/src/hot.rs:92-123](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/hot.rs#L92-L123) |
| Fetch and taken jump handling | [component-libraries/evm/src/code/instruction.rs:144-223](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/code/instruction.rs#L144-L223) |
| Memory and calldata handlers | [component-libraries/evm/src/opcodes/mod.rs:330-392](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/opcodes/mod.rs#L330-L392) |
| Memory range check | [component-libraries/evm/src/bytes.rs:104-121](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes.rs#L104-L121) |
| Load range | [component-libraries/evm/src/bytes/read.rs:148-160](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes/read.rs#L148-L160) |
| Alignment tests for loads | [component-libraries/evm/src/bytes/read.rs:77-107](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes/read.rs#L77-L107) |
| Alignment tests for stores | [component-libraries/evm/src/bytes/write.rs:39-62](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes/write.rs#L39-L62) |
| Expansion calculation | [component-libraries/evm/src/opcodes/gas.rs:118-146](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/opcodes/gas.rs#L118-L146) |
| Per-extent fee and square | [component-libraries/evm/src/memory.rs:174-185](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/memory.rs#L174-L185) |
| Narrow multiplication | [src/dsl/build/helpers/multiply.rs:36-48](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/dsl/build/helpers/multiply.rs#L36-L48) |
| Square dimensions | [src/dsl/build/helpers/multiply.rs:108-149](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/dsl/build/helpers/multiply.rs#L108-L149) |
| Physical layout and group order | [src/dsl/build/layout.rs:178-198](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/dsl/build/layout.rs#L178-L198) |
| Helper scope identities | [src/dsl/build/layout.rs:291-307](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/src/dsl/build/layout.rs#L291-L307) |
| Storage fees and refunds | [component-libraries/evm/src/opcodes/gas.rs:25-81](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/opcodes/gas.rs#L25-L81) |
| Storage authentication | [component-libraries/evm/src/trie/mod.rs:353-372](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/trie/mod.rs#L353-L372) |

The following commands build the examples from the repository root and run a matched pair. Choose a new output directory. The example uses the same CPU numbering as the measurement host.

```bash
export RUSTUP_TOOLCHAIN=nightly-2026-12-09
export RUSTFLAGS='-C target-cpu=native'
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_TARGET_DIR="$PWD/target" RAYON_NUM_THREADS=12
cargo xtask codegen evm_block
cargo build --release --locked --features timings \
  --manifest-path examples/evm_block/Cargo.toml \
  --config 'profile.release.package.zoltraak-wg1-witness.codegen-units=256' \
  --config 'profile.release.package.zoltraak-wg2-witness.codegen-units=256' \
  --example opcode_cases --example prove_cost --example memory_fees
bin="$CARGO_TARGET_DIR/release/examples"
dir="$PWD/opcode-inputs"
"$bin/opcode_cases" "$dir"
export GLIBC_TUNABLES='glibc.malloc.hugetlb=1:glibc.malloc.mmap_threshold=524288:glibc.malloc.trim_threshold=4194304'
(
  set -eu
  args=(2 fresh --witness-workers 12)
  for name in add shl
  do
    read -r stem parent child expected < <(awk -v k="$name" '$1 == k' "$dir/cases")
    args+=("$parent" "$child" "$dir/$stem.rlp" "$dir/$stem.json" "$expected")
  done
  taskset -c 0-11 "$bin/prove_cost" "${args[@]}"
)
```

To reproduce each supplementary set, use a new output directory and append one flag after its path. Use `--transfers` for the three payment controls, `--shift-sweep` for the seven ADD and SHL mixtures, `--push-payments` for the nine fixed-gas blocks or `--dense-mul` for the four arithmetic loops. Each set has its own list of input hashes and trial order. All controls use the same proof driver.

For the full run, select inputs in the order of `position` within each `run` in the [trial file](data/trials.csv). Supply one group of five arguments per input. A dash permits comparison against the warm-up within the process. To compare across processes, capture the first process’s verified warm-ups with `EVM_BLOCK_CAPTURE_DIR` set to a new directory. Feed the matching proof file in the last argument for that case in the reverse run. Mainnet block and witness inputs are listed in the [compact ROM manifest](../data/inputs.csv).


After verifying the inputs, use `memory_fees 12 BLOCK.rlp WITNESS.json` from the same build for the memory accounting. Append more pairs of paths to process multiple blocks in order. The output uses zero-based case numbers. We repeated the 15 mainnet replays with this example, checking each of the four MLOAD and MSTORE handlers against the original diagnostic, and repeated block 24,647,140 with one witness worker. All counts and retained group indices agreed. The example also includes other instructions and inactive components that contain the fee helper.
