# Zoltraak zkEVM performance after shared memory expansion

[Two-page public summary](public/zkEVM-Osaka.pdf) · [Full public card](public/zkEVM-Osaka-detailed.pdf) · [Shareable tables](public/README.md)

## Engineering data

[Headline CSV](current-performance.csv) · [All costs in ns/gas](costs.csv) · [Block timings](data/current-blocks.csv) · [Focused recheck](remeasurement.csv) · [Earlier signed blocks](earlier-blocks.csv) · [Opcode estimates](opcodes.csv) · [Signed initialization](transactions.csv) · [Account access](account-access.csv)

## Witness plus proof on 15 mainnet blocks

One pass contains 4,532 transactions and 445,399,117 execution gas. Each time starts with witness generation and includes statement setup, packing and the prover. It ends before verification. Key generation, input decoding, serialization, file I/O and blob gas are excluded. Rates use decimal millions of gas.

| Physical cores | Witness workers | Average MGas/s | Median | Worst | Best | Sustained | Seconds per pass |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 4 | 2.127 | 2.080 | 1.705 | 2.681 | 2.127 | 209.42 |
| 12 | 12 | 4.647 | 4.633 | 3.615 | 5.998 | 4.702 | 94.72 |
| 24 | 24 | 6.135 | 6.024 | 4.692 | 8.010 | 6.252 | 71.24 |
| 24 | 12 | 6.167 | 6.033 | 4.694 | 8.098 | 6.301 | 70.69 |

Each configuration runs twice, in opposite block orders. A process builds one key, warms up on all 15 blocks, then times two passes with fresh buffers. The four block statistics use 15 equally weighted rates, each calculated from that block’s gas and its four-proof mean time. Sustained throughput divides all gas by all elapsed time. [Pass results](data/current-passes.csv) retain the spread. [IOP shares](current-performance.csv) partition the entire witness-plus-proof interval. Keccak excludes callbacks assigned to the common rounds. BitZ covers the inner multiplication proof. Rest includes all other work, including witness generation.

### Paired comparison at 12 cores

On the [same 15 blocks](comparison.csv), the prepaid word split sustained 4.690 MGas/s and shared expansion sustained 4.721 MGas/s (+0.68%). The current build had a shorter mean time on 11 of the 15 blocks. The throughput change was +0.64% in forward order and +0.71% in reverse order.

An interrupted warm-up contributed no timings. We restarted the comparison in full. This separate run followed the headline measurements in the order Split, Current, Current, Split with 12 witness workers. The last two processes reversed the block order. Each process warmed up on all 15 blocks, then timed two passes. The [paired trials](data/comparison-trials.csv) and [process data](data/comparison-runs.csv) are excluded from both the headline and the opcode calibration. Each comparison uses one machine and two run orders. Small differences may reflect timing variation.

## Three different gas denominators

The [combined cost table](costs.csv) gives each row a method, gas basis and build. Filter by scope before comparing costs. The account view includes code loading and overlaps the opcode view. The signed blocks come from a separate set of measurements. Earlier measurements use the original compact ROM build.

| Question | Numerator | Denominator | Evidence |
| --- | --- | --- | --- |
| How fast does the block finish? | Measured wall time including setup transactions and surrounding instructions | Execution gas from the block header | [Fresh controls](remeasurement.csv) |
| What does an opcode contribute? | Work assigned to the instruction, priced at the calibration rates | Its gross nonfault gas before refunds and excluding child execution | [Opcodes](opcodes.csv), [paths](variants.csv) and [precompiles](precompiles.csv) |
| What does signed setup cost? | Work before launching the destination | Intrinsic gas for all signed transactions | [Setup phases and alternate denominators](transactions.csv) |

All cost columns use ns/gas unless labeled otherwise. Lower is faster. For one gas basis and time interval, 1,000 divided by ns/gas gives MGas/s. A modeled opcode rate cannot be interpreted as a complete block rate.

## Adjusted routine costs on 12 cores

The first two cost columns are estimates from the observed path mix. The last two reprice the earlier implementations with the same new unit prices, holding the machine calibration fixed. The full tables retain per-build prices and historical figures.

| Routine | Nonfault visits | Prover ns/gas | Witness + proof ns/gas | Original at current rates | Split at current rates |
| --- | ---: | ---: | ---: | ---: | ---: |
| MLOAD | 443,265 | 420.23 | 519.23 | 967.03 | 519.95 |
| MSTORE | 561,232 | 246.48 | 302.36 | 538.70 | 367.85 |
| MSTORE8 | 5,414 | 479.39 | 577.47 | 1,012.90 | 1,012.90 |
| KECCAK256 | 73,151 | 316.70 | 361.85 | 390.02 | 390.02 |
| CALLDATACOPY | 13,387 | 409.25 | 476.87 | 493.84 | 493.84 |
| CODECOPY | 6,543 | 499.55 | 585.72 | 717.03 | 717.03 |
| RETURNDATACOPY | 8,024 | 762.23 | 878.20 | 1,021.70 | 1,021.70 |
| MCOPY | 2,540 | 306.45 | 348.98 | 385.79 | 385.79 |

Signed setup costs **317.71 ns per intrinsic gas** with witness generation and proof, or 8.578 ms per transaction. The denominator is 122,366,464 intrinsic gas, made up of 95,172,000 base gas plus data, creation, access list and authorization charges. Dividing the same time by base gas alone gives 408.49 ns/gas. Spreading it across all block gas gives 87.29 ns/gas. The 13 phase rows are disjoint. Summary rows overlap. [Full work allocation](data/coverage.csv) assigns signed setup 39.62% of modeled time.

### Ordinary account access

The standard opcode tables keep contract code loading in shared work. The account view adds only the synchronous code resolution, byte loading and hashing nested in each visit. This reallocates the same work. Adding both views would double count it. All figures here use the ordinary ZisK sample. They describe the observed mix of contract sizes and reuse. They do not estimate worst-case behavior. Child execution, account trie work and block-wide setup stay separate.

| Opcode | Visits | Own gas | Handler ns/gas | Code ns/gas | Combined ns/gas |
| --- | ---: | ---: | ---: | ---: | ---: |
| EXTCODESIZE | 4,529 | 3,025,400 | 2.96 | 241.67 | 244.63 |
| CALL | 11,892 | 25,762,133 | 3.25 | 64.37 | 67.62 |
| DELEGATECALL | 4,926 | 5,243,912 | 5.52 | 285.85 | 291.37 |
| STATICCALL | 9,846 | 4,236,233 | 13.65 | 143.28 | 156.93 |

[Loading phases](data/code-loading.csv) separate resolution and sealing, reading bytes, buffering, absorption and Keccak. The two combined columns on page 7 include this work.

## Focused signed-block recheck

Each synthetic block has about 12 MGas and includes transaction setup, the target operation and supporting instructions. The next table reports the mean of four whole-block times divided by the block’s gas. Each run uses 12 physical cores and 12 witness workers.

| Case | Gas used | Original ns/gas | Split ns/gas | Current prover ns/gas | Current witness + proof ns/gas | Current MGas/s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mstore | 11,999,040 | 416.55 | 296.54 | 239.35 | 300.39 | 3.329 |
| mstore-aligned | 11,999,040 | 403.11 | 285.64 | 231.83 | 290.31 | 3.445 |
| mstore-cross | 11,999,040 | 462.61 | 403.46 | 333.43 | 407.14 | 2.456 |
| mstore-growth | 11,990,720 | 418.66 | 383.64 | 276.36 | 330.32 | 3.027 |
| mload | 11,997,360 | 450.36 | 375.20 | 312.08 | 379.98 | 2.632 |
| mload-aligned | 11,997,360 | 436.91 | 362.30 | 302.50 | 369.71 | 2.705 |
| mload-cross | 11,997,360 | 495.12 | 413.61 | 351.77 | 428.94 | 2.331 |

The focused set has seven repeat measurements of the original load/store blocks, eight growth controls, five drift checks and three calibration blocks. The processes ran in the order Original, Split, Current, Current, Split, Original. The last three reversed block order. Each process warms up each case once and then records two full passes. [All measured means](data/measured-by-build.csv) and [individual trials](data/focus-trials.csv) retain the per-order timings.

The drift controls were fixed before timing. We sorted the 71 non-target workloads with zero MLOAD and MSTORE visits by SHA-256 of the word-only revision, a colon and the case name. The [five smallest hashes](data/drift-selection.csv) selected SHL, SWAP6, CALLDATALOAD with empty input, DUP6 + POP and JUMPI. The median change in end-to-end cost on the **same original executable** was −0.84%, with a range from −2.57% to +0.43%. Each control includes [one MSTORE8 and one RETURN](data/drift-counts.csv) in the standard withdrawal request contract. The same-binary comparison isolates timing drift from these changed paths.

## Attribution and calibration

The model pools the mean measured time and corresponding work from blocks 25,229,957, 24,628,608 and 24,626,900, totaling 39,013,696 gas. For each build and phase it divides time by the pooled unit count. It then prices each routine’s workload across all 15 blocks. For the prover, sum the first six unit costs. For end to end, also include the final three.

| Time interval | Unit for allocating the interval |
| --- | --- |
| Remaining prover after subtracting the five named groups below | Witness words |
| Boolean preparation, projection, rounds and normalization | Live 64-bit Boolean packs |
| Upper product tree and product rounds | Channel slots |
| Product preparation outside the upper tree | Rounded 64-bit words per individual tuple |
| Paired and packed Keccak rounds, excluding common callbacks | Keccak permutations |
| Full Mul256 reduction, including work outside the inner BitZ IOP | Mul256 calls |
| Witness generation outside writer allocation and writing | Component visits |
| Writer allocation and writing | Output words including target and tuple buffers |
| Statement and packing | Witness words |

The [unit rates](data/weights.csv) include forward and reverse fits as a sensitivity check. The order ranges are descriptive. The [attribution ledger](data/attribution.csv) records direct visits and their gas once. Storage work is divided across matching accesses to each authenticated key. The nested code rows support the separate account view. Code closing rows belong to the instructions that first read the corresponding records. Fault costs remain outside the opcode numerators. STOP, RETURN, REVERT and fault-only INVALID have no quoted rate. A dash means no usable per-gas rate.

The observed sample covers 148 opcodes and nine precompiles. We repriced all observed operations from the current counters. Two opcode and nine precompile estimates available solely from earlier synthetic cases remain in [legacy opcodes](data/legacy-opcodes.csv) and [legacy precompiles](data/legacy-precompiles.csv). Those historical figures are excluded from the new estimates. Pages 11 and 12 show [the other 67 measured signed blocks](earlier-blocks.csv) from the original compact ROM build. Their costs were recalculated from the [earlier raw timings](../../instruction-rom/opcode-gas/data/trials.csv) in ns per whole-block gas. They remain separate from current measurements.

Comparing the [whole-block predictions](data/model-checks.csv) with independent 12-core measurements on the 12 blocks outside the fit gives a median absolute error of **2.72%** and a maximum absolute error of 12.10%. This checks whole blocks. Individual opcode errors can be larger. The observation and trace-joining tools used for routine attribution are unpublished. The ledger, [block work](data/mainnet-work.csv), rates and [trial timers](data/mainnet-trials.csv) allow the arithmetic to be checked.

## Memory paths and fixed costs

The [coverage table](memory-coverage.csv) counts 1,172,480 successful memory checks, including 930,281 prepaid ranges, 236,493 increases of one through four words and 5,706 larger increases. Each CALL-family visit contributes a single combined check. CALL input and output ranges are validated independently. Billing the farther end once preserves the difference in the two rounded memory costs.

The [word-access distribution](distribution.csv), [increment histogram](increments.csv) and [candidate thresholds](cutoffs.csv) describe the original sample. The [cutoff comparison](preview.csv) and [block-level preview](preview-by-block.csv) vary only MLOAD and MSTORE pricing and count raw Boolean targets. These are structural measurements. The [final path sizes](paths.csv), [per-case counts](path-counts.csv), [fault paths](fault-paths.csv) and [live cells](cells.csv) compare the earlier word split with the shared version. Their base columns refer to the prepaid split and their narrow columns refer to the current build.

The [linear-layer table](linear-layer.csv) includes matrix support, nonzeros, weighted entries, packed dimensions and VSpark size.

| Metric | Original | Split | Current | Change from split |
| --- | ---: | ---: | ---: | ---: |
| Paths | 1,088 | 1,094 | 1,185 | +8.32% |
| Support rows | 264,938 | 264,938 | 264,938 | +0.00% |
| Support columns | 10,628,816 | 10,639,372 | 10,656,955 | +0.17% |
| Nonzeros | 69,257,723 | 69,310,454 | 69,063,222 | −0.36% |
| Weighted entries | 344,449 | 345,190 | 358,277 | +3.79% |
| Point products | 770,135 | 772,273 | 808,783 | +4.73% |
| VSpark bytes | 14,991,256 | 15,036,312 | 15,715,326 | +4.52% |
| Static witness bits | 11,005,538 | 11,017,765 | 11,049,125 | +0.28% |
| Static Boolean targets | 5,176,475 | 5,181,985 | 5,001,938 | −3.47% |

## Builds and checks

All builds used Rust nightly 2026-12-09, native CPU instructions, 16 release codegen units and 256 for each generated witness crate. LTO was disabled and timings enabled. Each process used one hardware thread per selected core on the same AMD EPYC 7443P, starting at CPU 0. [Run metadata](data/runs.csv) includes binary hashes, UTC times, peak memory and page faults. [Input hashes and proof identities](data/inputs.csv) cover all 35 distinct pairs.

The 360 headline proofs consist of 240 timed proofs and 120 warm-ups. The focused run adds 276 timed proofs and 138 warm-ups. An independent one-witness-worker reference run adds [30 verification checks](data/reference-trials.csv) outside the reported timings. Those 804 proofs and all 180 additional comparison proofs verified, for 984 total. Every timed proof matched its own build’s reference bytes. Mainnet proofs also matched across all core counts. The [witness checks](data/witness-checks.csv) matched every word across 35 inputs with one and twelve workers, covering 142,515,999,864 bytes.

| Build or check | Published source |
| --- | --- |
| Original compact ROM | [component-libraries/evm/src/bytes.rs:104-120](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/component-libraries/evm/src/bytes.rs#L104-L120) |
| Original block timings | [examples/evm_block/src/lib.rs:278-330](https://github.com/morgana-gpt/zoltraak/blob/749713c174fa7d2a9dbdafc85291186dc567b73c/examples/evm_block/src/lib.rs#L278-L330) |
| Prepaid MLOAD and MSTORE split | [component-libraries/evm/src/bytes.rs:122-156](https://github.com/morgana-gpt/zoltraak/blob/d6725b6f26c33bed5e85a426f5e5a23739a803d2/component-libraries/evm/src/bytes.rs#L122-L156) |
| Word-only revision used to seed control selection | [component-libraries/evm/src/bytes.rs:122-158](https://github.com/morgana-gpt/zoltraak/blob/c4cb76472c127ef5a809964c890618a32d2645f8/component-libraries/evm/src/bytes.rs#L122-L158) |
| Current shared pricing | [component-libraries/evm/src/memory.rs:174-256](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/memory.rs#L174-L256) |
| Four-word remainder calculation | [component-libraries/evm/src/memory.rs:195-208](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/memory.rs#L195-L208) |
| Stack operand validation | [component-libraries/evm/src/opcodes/gas.rs:116-140](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/opcodes/gas.rs#L116-L140) |
| Fixed and variable width access | [component-libraries/evm/src/bytes.rs:104-148](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/bytes.rs#L104-L148) |
| Paired call ranges | [component-libraries/evm/src/bytes.rs:187-222](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/bytes.rs#L187-L222) |
| Shared CALL fee | [component-libraries/evm/src/opcodes/gas.rs:164-176](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/opcodes/gas.rs#L164-L176) |
| Signed range cases | [examples/evm_block/tests/block.rs:205-300](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/tests/block.rs#L205-L300) |
| Gas and rounding sweep | [examples/evm_block/tests/block.rs:87-162](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/tests/block.rs#L87-L162) |
| Proof and workspace checks | [examples/evm_block/tests/block.rs:913-953](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/tests/block.rs#L913-L953) |
| Opcode coverage checks | [component-libraries/evm/tests/osaka.rs:544-585](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/tests/osaka.rs#L544-L585) |
| Serial and parallel witnesses | [examples/evm_block/examples/witness_cost.rs:28-58](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/examples/witness_cost.rs#L28-L58) |
| Memory extent counters | [examples/evm_block/examples/memory_growth.rs:25-48](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/examples/memory_growth.rs#L25-L48) |
| Independent debit checks | [examples/evm_block/examples/memory_growth.rs:83-141](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/examples/memory_growth.rs#L83-L141) |
| Live Boolean group counts | [examples/evm_block/examples/memory_fees.rs:126-144](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/examples/memory_fees.rs#L126-L144) |
| Growth controls | [examples/evm_block/examples/opcode_cases.rs:421-471](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/examples/opcode_cases.rs#L421-L471) |
| Mixed stores | [examples/evm_block/examples/opcode_cases.rs:381-419](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/examples/opcode_cases.rs#L381-L419) |
| Timing boundaries | [examples/evm_block/src/lib.rs:274-330](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/src/lib.rs#L274-L330) |
| Proof comparison | [examples/evm_block/examples/prove_cost.rs:149-180](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/examples/prove_cost.rs#L149-L180) |
| IOP timers | [src/verifier/prover/layer.rs:471-634](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/src/verifier/prover/layer.rs#L471-L634) |
| External code access | [component-libraries/evm/src/opcodes/external.rs:14-58](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/opcodes/external.rs#L14-L58) |
| Call resolution | [component-libraries/evm/src/opcodes/message.rs:64-98](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/opcodes/message.rs#L64-L98) |
| Transaction decoding | [component-libraries/evm/src/transaction/envelope.rs:119-275](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/component-libraries/evm/src/transaction/envelope.rs#L119-L275) |
| Withdrawal request fixture | [examples/evm_block/fixtures.rs:70-77](https://github.com/morgana-gpt/zoltraak/blob/2a1078523afb466ab4fc05f38d3f0d2bf352f65e/examples/evm_block/fixtures.rs#L70-L77) |
