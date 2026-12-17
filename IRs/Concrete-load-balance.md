# Component populations in two retained nested messages

These measurements describe the retained **922-component baseline**, using packed nine-word execution controls. The primary efficiency-review scope has **853 components** after excluding 69 uncalled standalone Lean helpers. They are not measurements of the current optimized catalogue. Both messages are fully closed admitted-message witnesses: a nested CALL that succeeds and a matching nested CALL that reverts. They share much of their program and setup; they are two small cases, not a representative transaction sample.

## Components, visits and families

A **component** is one fixed collection of matrix rows and ports with a physical component ID in the fixed compiled catalogue. A **visit** is one instance of that component, represented by one witness frame. Let nᵢ be the number of visits to component i in one message.

A **family** here is a descriptive collection of related components. The family column and explicit ID membership in [the family report](Concrete-load-balance-families.csv) define this grouping. It is not an extra execution unit or a claim that its IDs share a matrix. Different alignment or conformation IDs remain different components for batching, even when their execution-control opcode byte is the same.

The 922-component source has 887 Lean-exported definitions and 35 Rust-linked definitions. The proof adapter appends 13 separately identified components, giving 935 total. The primary review contains 853 components: the 922 source components minus the 69 definitions marked `unused_pure_helper` in the maintained component catalogue. All 69 names were matched to the frozen source and verified to have zero visits in both messages. Their original IDs remain in the fixed compiled program; this is a reporting filter. The CSV files retain the complete 922 source and 935 proof mappings, with an explicit `review_status` field.

## What load imbalance means here

We measure how the visits and matrix work are distributed across physical IDs. Counts alone do not measure work: a visit to a four-row routing component and a visit to a several-thousand-row opcode component have different costs. These reports provide both counts and visit-weighted rows, terms and port words. They do not measure thread scheduling, critical paths or achieved throughput.

For component i, static rows rᵢ and terms tᵢ count its own compiled Boolean matrix once. Dynamic totals are Σ nᵢrᵢ and Σ nᵢtᵢ. A Boolean term is one wire occurrence or nonzero constant in the three row forms. Calls are accounted for through their actual callee visits, rather than recursively charging the caller a second time. Native Keccak and integer-product relations are reported separately; a zero Boolean-row count does not make a native visit free. These are the [maintained matrix-cost definitions](https://github.com/morgana-gpt/zoltraak/blob/cf4685284fa3ad8be919091e9a5581fc42a7a4f6/src/programs/evm/message_witness.rs#L151-L196).

A port word is a declared field in a send or receive tuple. The count includes constants, both sides of call receipts, and cancelling inactive pairs in the component shape. It excludes common-bus zero padding. It is a descriptor-size accounting measure, not measured memory traffic or proof bandwidth.

## Per-ID populations

| Review-scope quantity | Nested success | Nested revert |
|---|---:|---:|
| Visits | 428 | 277 |
| Active IDs | 116 | 116 |
| Zero-visit IDs | 737 | 737 |
| Singleton IDs | 48 | 56 |
| IDs with 1–3 visits | 77 | 105 |
| IDs with 1–7 visits | 106 | 111 |
| Median visits per active ID | 2.0 | 2.0 |
| Maximum visits to one ID | 64 | 32 |

Only 129 reviewed IDs occur in either message; 103 occur in both and 724 of the 853 reviewed IDs occur in neither. The complete 922-component catalogue has 793 IDs unvisited in both messages, including the 69 excluded helpers. “Low count” describes these messages, not the probability of an opcode or exception in general.

| Visit count per ID | Success IDs | Success visits | Revert IDs | Revert visits |
|---|---:|---:|---:|---:|
| 0 | 737 | 0 | 737 | 0 |
| 1 | 48 | 48 | 56 | 56 |
| 2-3 | 29 | 60 | 49 | 103 |
| 4-7 | 29 | 120 | 6 | 29 |
| 8-15 | 5 | 52 | 2 | 19 |
| 16-31 | 4 | 84 | 2 | 38 |
| 32-63 | 0 | 0 | 1 | 32 |
| 64+ | 1 | 64 | 0 | 0 |

The top five IDs by visit count account for 34.6% of success visits and 32.1% of revert visits. The top five by Boolean rows account for 53.4% and 48.8% of dynamic Boolean rows. Each ranking uses its own metric.

## Static program area and dynamic matrix work

| Matrix accounting | Review (853) once | Source (922) once | Success active IDs once | Revert active IDs once |
|---|---:|---:|---:|---:|
| Witness words | 44,222 | 45,246 | 4,485 | 4,316 |
| Boolean rows | 1,009,952 | 1,047,052 | 90,953 | 91,333 |
| Boolean terms | 5,943,629 | 6,223,292 | 552,695 | 552,321 |
| Port words | 99,980 | 100,926 | 10,833 | 10,349 |

The 69 excluded helpers contribute 37,100 static rows and 279,663 static terms, with no dynamic contribution here. These are compiled matrix costs, not raw netlist gate counts. A component with zero visits still belongs to the fixed program and can determine the allocated axes. The compiler derives [global dimensions from all component definitions](https://github.com/morgana-gpt/zoltraak/blob/cf4685284fa3ad8be919091e9a5581fc42a7a4f6/src/verifier/program.rs#L156-L212), independently of this message’s counts. In this baseline, input bits 16 and output bits 15 are set by SHA256/RIPEMD compression components with zero visits; the component axis is ten bits. The source’s 52-word maximum tuple and the adapter’s 56-word maximum both round to a six-bit tuple axis. This fixed program area is distinct from dynamic visit imbalance.

| Visit-weighted source work | Nested success | Nested revert |
|---|---:|---:|
| Boolean rows | 302,968 | 220,754 |
| Boolean terms | 1,889,756 | 1,423,919 |
| Logical port words | 31,438 | 20,156 |
| Send/receive tuples | 2,467 | 1,662 |
| Raw witness words | 15,084 | 9,764 |
| Native Keccak permutations | 17 | 11 |
| Native integer products | 0 | 0 |

Boolean concentration is not whole-prover load: the 17/11 native Keccak permutations have no rows in this Boolean proxy and still require real permutation work. No ideal-worker or max-task throughput estimate is inferred from the row proxy. The busiest ID is `trie_child_reference_decode` (ID 526), with 64/32 visits. `trie_branch_pair_skip` (ID 696) has 29 success visits but contributes only 116 Boolean rows; it contributes 2,610 port words. Counts, row work and port work therefore identify different concentrations.

The largest dynamic Boolean-row contributors are:

| ID / exact component name | Success visits / rows | Revert visits / rows |
|---|---:|---:|
| 222: `opcode_family_PUSH1_0x60_to_PUSH32_0x7F_variant_1` | 18 / 47,520 | 18 / 47,520 |
| 526: `trie_child_reference_decode` | 64 / 47,168 | 32 / 23,584 |
| 532: `trie_account_decode` | 4 / 25,544 | 2 / 12,772 |
| 920: `keccak_final` | 14 / 23,324 | 8 / 13,328 |
| 141: `node_hash_final_0` | 10 / 18,220 | 5 / 9,110 |
| 90: `copy_fragment_separate` | 2 / 10,566 | 2 / 10,566 |

For example, the PUSH component contributes 394,740 terms in each message: 20.9% of success terms and 27.7% of revert terms. Exact per-ID static and dynamic rows, terms, witness words and ports are in [the component report](Concrete-load-balance-components.csv).

## Family distribution does not imply compatible batches

The descriptive map has 236 families in the review scope and 266 in the full source. Success visits 56 families and revert visits 58. Selected collections illustrate why both ID and family counts matter:

| Descriptive family | IDs review / full source | Active IDs success / revert | Visits success / revert | Boolean rows success / revert |
|---|---:|---:|---:|---:|
| opcode:PUSH1_0x60,PUSH32_0x7F | 3 / 3 | 1 / 1 | 18 / 18 | 47,520 / 47,520 |
| trie child reference codec | 1 / 1 | 1 / 1 | 64 / 32 | 47,168 / 23,584 |
| trie branch field parsing | 33 / 33 | 16 / 16 | 64 / 32 | 22,604 / 11,302 |
| trie account codec | 1 / 2 | 1 / 1 | 4 / 2 | 25,544 / 12,772 |
| authenticated node hashing | 8 / 8 | 2 / 2 | 20 / 10 | 21,440 / 10,720 |
| Keccak byte-slice service | 40 / 40 | 2 / 2 | 8 / 6 | 5,896 / 4,422 |

There are 64 success branch-field visits spread over 16 alignment IDs with four visits each; revert has two visits to each of those IDs. They are not one 64-visit or 32-visit batch. In contrast, all reference-decoder visits use the same ID. Pooling family counts would conceal this distinction. Any proposal to merge alignment components must also measure the resulting matrix growth; this report does not establish that tradeoff.

## Fixed-size same-ID batch occupancy

For a hypothetical batch size B, require each batch to contain only visits to one physical ID and do not combine messages. The available slots are BΣᵢ⌈nᵢ/B⌉ and occupancy is Σᵢnᵢ / (BΣᵢ⌈nᵢ/B⌉), with zero-count IDs contributing zero batches. This measures slot utilization under that rule; it is not the backend’s packing algorithm or a throughput simulation.

A row-weighted variant uses Σᵢnᵢrᵢ / (BΣᵢ⌈nᵢ/B⌉rᵢ). The [batch report](Concrete-load-balance-batches.csv) also gives term- and port-word-weighted variants. These exclude native work from the Boolean-row metric.

| B | Success visit occupancy | Success row occupancy | Revert visit occupancy | Revert row occupancy |
|---:|---:|---:|---:|---:|
| 8 | 39.34% | 35.88% | 27.92% | 27.83% |
| 16 | 21.75% | 19.73% | 14.55% | 14.54% |
| 32 | 11.43% | 10.33% | 7.46% | 7.55% |
| 64 | 5.77% | 5.20% | 3.73% | 3.78% |

Excluding the 69 zero-visit helpers leaves these batch occupancies unchanged. Pooling independently admitted messages could increase the per-ID counts and therefore improve this arithmetic occupancy. That possibility is not measured here: independent admission, resource ownership, public claims and any cross-message state ordering must still be composed correctly. No block-level integration or throughput result is claimed.

## Complete catalogue and proof-adapter counts

The full mapping remains available alongside the review filter:

| Scope | IDs | Success active / zero IDs | Revert active / zero IDs | Success / revert visits |
|---|---:|---:|---:|---:|
| Review | 853 | 116 / 737 | 116 / 737 | 428 / 277 |
| Full source | 922 | 116 / 806 | 116 / 806 | 428 / 277 |
| Complete proof | 935 | 128 / 807 | 127 / 808 | 464 / 312 |

All 13 appended proof-adapter IDs are listed below, including their zero counts. They contribute 36/35 visits and 301/273 frame words, and no Boolean rows or terms. Their public-transport work is separate from EVM program populations.

| ID / exact adapter component | Success visits | Revert visits |
|---|---:|---:|
| 922: `message_proof_entry` | 1 | 1 |
| 923: `message_proof_initial_allocator` | 1 | 1 |
| 924: `message_proof_message_authorization` | 1 | 1 |
| 925: `message_proof_environment` | 1 | 1 |
| 926: `message_proof_state_roots` | 1 | 1 |
| 927: `message_proof_set_header` | 3 | 3 |
| 928: `message_proof_warm_account` | 20 | 20 |
| 929: `message_proof_warm_slot` | 0 | 0 |
| 930: `message_proof_input_word` | 2 | 2 |
| 931: `message_proof_history_word` | 3 | 3 |
| 932: `message_proof_final_allocator` | 1 | 1 |
| 933: `message_proof_public_summary` | 1 | 1 |
| 934: `message_proof_public_event` | 1 | 0 |

The complete proof with 935 components has the same 302,968/220,754 Boolean rows and 17/11 native Keccak visits as its source. Exact adapter port words, frame words and per-ID counts are in the component report; the summary and batch report also provide separate complete-proof distributions.

## Actual execution tiles and commitment lanes

Actual packing decomposes each nᵢ into its set-bit powers of two, without rounding the number of visits to 8, 16, 32 or 64. For example, 18 is represented as 16 + 2. Those instance blocks are crossed with dyadic local-column intervals, so one visit can participate in several header tiles. The [packing implementation](https://github.com/morgana-gpt/zoltraak/blob/cf4685284fa3ad8be919091e9a5581fc42a7a4f6/src/verifier/prover/pack.rs#L160-L215) makes this distinction explicit.

The source has 132 canonical instance blocks for success and 130 for revert; [the dyadic report](Concrete-load-balance-dyadic.csv) lists their sizes. The full proof has 445/415 header tiles after column decomposition and public transport. These numbers are neither visit counts nor fixed-size batch counts.

| Actual commitment accounting | Nested success | Nested revert |
|---|---:|---:|
| Source frame words | 15,084 | 9,764 |
| Keccak checkpoint words (25 per permutation) | 425 | 275 |
| Public-proof transport words | 301 | 273 |
| Live packed words | 15,810 | 10,312 |
| Header logical domain | 16,384 | 16,384 |
| Written 1,024-word PCS lanes | 16 | 11 |
| Written words | 16,384 | 11,264 |
| PCS logical domain | 65,536 | 65,536 |

The extra checkpoint words are real committed Keccak state; they are not padded execution visits. Header bits 14 differ from the PCS minimum stack bits 16. Unwritten PCS lanes are implicit zero. Live/written-word ratios are 96.5%/91.5%; those ratios describe commitment-lane padding and must not be substituted for execution batch occupancy. [Per-active-ID packing details](Concrete-load-balance-packing.csv) preserve the actual header mapping.

## Provenance and limits

The retained source SHA-256 is `3340f0af861f154c250300acf79ea560394421dd5d67cc2578a62dee6022339a`. The 69-helper review filter comes from the maintained [excluded-helper list](Concrete-unused-helpers.csv), matched by exact component name rather than by a changing catalogue index. The exact compiler snapshot was local commit `6895c15af0f7586360859d79011917240b40f42b`; its public-boundary and packing behavior is documented in the [published baseline proof evidence](https://github.com/morgana-gpt/zoltraak/blob/cf4685284fa3ad8be919091e9a5581fc42a7a4f6/IRs/Concrete-message-proof.md#L129-L189). The source and both witnesses match the before/after graph-backend comparison. Changing the graph key did not change these counts, frames, headers or statements.

The extractor compiled the source once per extraction and read the retained actual frame vectors. Every nonzero ID/name/count and all row/term/frame-word totals were cross-checked against the maintained whole-message reports. Header word volumes were independently summed and matched the verified proof reports. No new proof, source test or backend optimization was added for this measurement.

[Provenance and checksums](Concrete-load-balance-provenance.json) identify source, witnesses, compiler rlib and complete HDD artifacts. [The summary](Concrete-load-balance-summary.json) contains count bands, independent concentration rankings, static/dynamic accounting and actual packing. The full external extraction and analysis scripts are retained on HDD under `/home/codex/work/evm-message-proof-artifacts/load-balance/`.

These messages contain only a small selected bytecode path, one nested call and a small authenticated trie frontier. They do not sample long loops, all arithmetic widths, large copies, precompile workloads, or varied transaction mixes. A general workload distribution and a fresh optimized-catalogue measurement remain necessary before choosing a program-wide load-balancing change.
