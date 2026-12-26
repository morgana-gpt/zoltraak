# What contributes to Boolean R1CS on 15 mainnet blocks?

**Curve point addition and instruction fetch account for 46.79% of live
Boolean targets together.** Fetch also moves the most data across components.
It accounts for 20.60% of I/O bits and 32.04% of tuple slots.
The two components are useful starting points for separate circuit work.
A reduction in their constraint counts would affect only part of prover time.

The [per-block counts](rcs-workload.csv) cover 4,532 transactions and
445,399,117 execution gas **across 15 blocks**. Individual blocks used
5,443,474 to 58,862,996 gas. The largest gas limit was 60,000,000.
Each proof verified against its expected parent and block hashes. The gas
figures come from the corresponding RLP headers. The sample consists of
available ZisK block replays, with five standalone Osaka cases excluded.

## Where the work comes from

The blocks contain 91,170,500,721 live Boolean targets and no field targets.
The group totals below count the targets of the components in each module.
Calls to a helper count toward the helper's own module. Each share divides
the group's combined count by the total across all blocks.

| Component group | Boolean targets | Overall share | Min–max per block |
| --- | ---: | ---: | ---: |
| Curve operations | 31,425,907,935 | 34.47% | 27.53–53.15% |
| Opcode bodies | 22,549,641,185 | 24.73% | 12.52–30.98% |
| Transaction engine, including instruction fetch | 14,957,881,874 | 16.41% | 8.89–21.30% |
| Trie | 10,094,527,832 | 11.07% | 9.03–15.25% |

These four groups account for 86.68% of the total. Their largest individual
components are below. The pack count rounds each call up to a multiple of
64 targets before pruning all-zero groups. In total this gives 1,466,260,505
groups of 64, each with three operands.

| Component within the group | Calls | Boolean targets | Share of targets | Share of packs |
| --- | ---: | ---: | ---: | ---: |
| [Curve point addition](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/component-libraries/evm/src/precompile/curve.rs#L152-L156) | 2,450,467 | 28,047,913,190 | 30.76% | 30.03% |
| [PUSH1 to PUSH32](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/component-libraries/evm/src/opcodes/mod.rs#L249-L261) | 5,046,873 | 6,118,948,384 | 6.71% | 6.63% |
| [Instruction fetch](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/component-libraries/evm/src/transaction/engine.rs#L232-L241) | 21,673,457 | 14,607,910,018 | 16.02% | 16.26% |
| [Trie branch](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/component-libraries/evm/src/trie/mod.rs#L258-L266) | 277,730 | 6,159,801,863 | 6.76% | 6.58% |

The replay also exercised 20,430,618 custom Mul256 calls and 1,548,237
custom Keccak calls. Those use separate prover paths. Point addition can
serve multiple callers, so its share alone cannot isolate signature costs.

## SHA-256

The compressor ran 690 times. At 23,296 targets per call it contributed
16,074,240 targets, or **0.01763%**. Including the 324 SHA-256 precompile
calls and their [shared data and padding steps](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/component-libraries/evm/src/precompile/digest.rs#L100-L129)
brings the count to 22,021,021, or **0.02415%**. No RIPEMD-160 calls
occurred in the sample. Attribute the shared steps separately if both
digests occur. The compressor is also used for
[block requests](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/component-libraries/evm/src/block/requests.rs#L27-L33).
The wider figure excludes unrelated work in those callers.

Block 26,235,159 used 57,734,946 gas and contributed 443 compressions.
On that block alone, compression accounted for 0.08043% of Boolean targets
and the wider measure reached 0.11260%. The combined totals above include
the block once.

## Reproducing the rankings

Use the [timings export](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/examples/evm_block/src/main.rs#L28-L31)
and verified block proof files from a single build. The
[component ranker](https://github.com/morgana-gpt/zoltraak/blob/630305a6f31169bc62a721e8f4881f10c50e9df5/scripts/profile_components.py#L40-L73)
sums calls by physical path before merging paths with the same name.
Use the observed column. The fixed-call upper bound assumes every call
chooses its most expensive path.

```sh
python3 scripts/profile_components.py stats.json proofs/*.json --aggregate --by boolean_targets
python3 scripts/profile_components.py stats.json proofs/*.json --aggregate --by boolean_packs
python3 scripts/profile_components.py stats.json proofs/*.json --aggregate --by tuple_slots
python3 scripts/profile_components.py stats.json proofs/*.json --aggregate --by io_bits
```

Only include the 15 mainnet proofs in that directory. The ranker checks
component counts and input lengths. It relies on the caller to verify each
proof and match the program version. The CSV also lists the call counts
and denominators used for the SHA-256 shares.
