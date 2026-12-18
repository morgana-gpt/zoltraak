# Old-RCS occupancy from retained execution metadata

Existing connected **constructed admitted-message witnesses** are cold: the maintained 897-component nested-success fixture has 5.729% nominal Boolean lane occupancy; nested revert has 4.116%. Twelve unscaled storage controls span 4.046–27.405%. Cold components (fewer than 64 visits) contribute 89.478–100% of nominal packs in those storage controls. In contrast, the earlier large storage benchmarks achieve 99.452–100% occupancy by deliberately replicating already closed workloads. Neither distribution is a measured signed-block RCS trace.

This is read-only metadata analysis: 26 retained cases, 50 hashed inputs, no compiler, witness execution, prover or timing experiment. It does not use the all-once catalogue or the newer 397-source ratio to forecast a whole block.

## Metric and limits

For original source component i, nᵢ is its actual retained frame count and Gᵢ its static Boolean row count. Nominal row packs P = Σ Gᵢ ceil(nᵢ/64); live scalar rows L = Σ Gᵢ nᵢ; nominal occupancy = L/(64 P). Source B = 64 Σ wᵢ nᵢ physical witness bits. M_bool = Σ mᵢ nᵢ Boolean affine occurrences, including affine constants. Source B excludes donor-generated Keccak midpoint words; M_bool excludes packet/native matrix terms that these metadata files do not enumerate. Tuple-slot and reported Keccak/Mul/native/port-word counts remain separately available. They are not silently absorbed into M_bool. [Extractor definitions:23–65](https://github.com/morgana-gpt/zoltraak/blob/5245f8be54663af8c984a90e6e3560777fd4d9c1/benchmarks/real-occupancy/analyze.py#L23-L65).

P is a capacity measure, **not a measured retained-zero-filter count or time**. The production Rs64 path drops an entire Boolean row if all its original A/B/C words are zero across its visits ([layer.rs:255–274](https://github.com/morgana-gpt/zoltraak/blob/5c323d422cffab3b07b57d74058781b19355506c/src/verifier/prover/layer.rs#L255-L274)). The available count reports do not reveal that data-dependent retention. No padding factor below is presented as a prover speedup, allocated peak memory or proof-size multiplier. Distinguished Keccak/Mul arithmetic, packet products, contraction/tiling and PCS need their own accounting.

## Maintained 897-source witness snapshot

These seven genuine generated component/frame traces come from constructed CALL/CREATE/storage/revert message plans. They are not reference-chain transactions. Frame directory length, every active frame width, per-name visit counts and weighted Boolean row/term/word totals match the retained compiled-cost CSV and message reports. The CSV has SHA256 591581b2915cffa6341c4be2c547fb3a28ed8fa6dd300e1c706cf7ec574302ee; the source overlay recorded with it is 7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd. No current compiler was rerun and no cross-version layout equivalence is assumed.

| Constructed case | Active Boolean defs | Max visits | L scalar rows | P nominal packs | Occupancy | Cold pack share | B source bits | M_bool |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| journal_nested/success | 93 | 64 | 293,098 | 79,939 | 5.729% | 99.078% | 957,312 | 1,811,850 |
| journal_nested/revert | 93 | 32 | 210,841 | 80,046 | 4.116% | 100.000% | 616,832 | 1,346,075 |
| journal_create/deploy | 81 | 20 | 126,564 | 58,213 | 3.397% | 100.000% | 459,584 | 804,315 |
| journal_create/revert | 55 | 20 | 59,974 | 46,673 | 2.008% | 100.000% | 249,408 | 376,560 |
| journal_create/fault | 47 | 20 | 47,900 | 38,830 | 1.927% | 100.000% | 215,360 | 304,366 |
| journal_repeated_revert/value_transfer | 95 | 33 | 292,744 | 84,704 | 5.400% | 100.000% | 766,464 | 1,913,473 |
| journal_repeated_revert/plain_checkpoint | 95 | 33 | 285,802 | 82,264 | 5.428% | 100.000% | 750,336 | 1,873,633 |

Nested success visits 108 of 897 source definitions; 93 have Boolean rows. Inactive definitions do not receive a fictitious once-each pack. Its only component reaching 64 visits is trie_child_reference_decode; cold definitions still account for 99.078% of P. Its largest pack contributors are:

| Source component | Visits | Static Boolean rows | Nominal packs |
|---|---:|---:|---:|
| trie_account_decode | 4 | 6,386 | 6,386 |
| helper_CALL_0xF1_entry_transfer | 1 | 5,455 | 5,455 |
| copy_fragment_separate | 2 | 4,707 | 4,707 |
| opcode_SSTORE_0x55_variant_2 | 1 | 4,206 | 4,206 |
| trie_account_value_distinct_leaf_leaf | 2 | 4,026 | 4,026 |
| opcode_family_LOG0_0xA0_to_LOG4_0xA4_variant_1 | 1 | 3,837 | 3,837 |

This points to account decoding, entered-call logic, copying and storage source granularity as candidates to inspect if they remain cold on a real block. It does not prove that arbitrary rows can be interchanged or that these rows are all data-retained.

## Unscaled storage controls versus replicated benchmarks

The storage snapshot uses its own historical 985-source catalogue, with 13 boundary adapters in the complete proof key. Published summary rows use original source counts; the data preserve the complete-key view separately. The 12 base storage witnesses passed their retained harness validations; that provenance explicitly generated no proofs at that fixture stage. The separate large repeated runs and two nested runs have existing accepted complete proofs. This analysis does not rerun them.

| Unscaled storage case | Max visits | L | P | Occupancy | Cold pack share |
|---|---:|---:|---:|---:|---:|
| storage_32_sload_single | 48 | 130,522 | 50,410 | 4.046% | 100.000% |
| storage_32_sload_repeat8 | 48 | 158,931 | 53,683 | 4.626% | 100.000% |
| storage_32_sload_distinct8 | 176 | 410,947 | 60,203 | 10.666% | 96.327% |
| storage_32_sstore_single | 96 | 234,043 | 56,610 | 6.460% | 97.396% |
| storage_32_sstore_repeat8 | 96 | 303,180 | 69,969 | 6.770% | 97.893% |
| storage_32_sstore_distinct8 | 352 | 793,772 | 72,671 | 17.067% | 93.899% |
| storage_4096_sload_single | 80 | 184,472 | 54,826 | 5.257% | 97.311% |
| storage_4096_sload_repeat8 | 80 | 212,881 | 58,099 | 5.725% | 97.463% |
| storage_4096_sload_distinct8 | 336 | 691,848 | 63,288 | 17.081% | 93.013% |
| storage_4096_sstore_single | 160 | 341,766 | 61,030 | 8.750% | 96.364% |
| storage_4096_sstore_repeat8 | 160 | 410,903 | 74,389 | 8.631% | 97.017% |
| storage_4096_sstore_distinct8 | 672 | 1,354,676 | 77,238 | 27.405% | 89.478% |

Even the 4,096-key/distinct-eight-store control has a hot helper at 672 visits while 89.478% of nominal packs belong to cold components. A single maximum visit count is therefore insufficient; the row-weighted distribution matters.

| Earlier deliberately repeated workload | Occupancy | Cold pack share |
|---|---:|---:|
| original_x512 | 100.000% | 0.000% |
| storage_32_sload_x448 | 100.000% | 0.000% |
| storage_32_sstore_x188 | 99.452% | 0.000% |
| storage_4096_sload_x448 | 100.000% | 0.000% |
| storage_4096_sstore_x188 | 99.632% | 0.000% |

Those repetitions multiply almost every original count, retain one public entry, and freshen public-row addresses. The original benchmark explicitly says that this is not a larger EVM message, transaction batch or block ([storage_control.rs:35–85](https://github.com/morgana-gpt/zoltraak/blob/5c323d422cffab3b07b57d74058781b19355506c/benchmarks/storage-control/storage_control.rs#L35-L85), [scope:419–425](https://github.com/morgana-gpt/zoltraak/blob/5c323d422cffab3b07b57d74058781b19355506c/benchmarks/storage-control/storage_control.rs#L419-L425)). Its dense occupancy cannot stand in for real-block load balancing.

## What this says about the old backend

For any fixed active catalogue, 0 ≤ 64 P − L ≤ 63 Σ_active Gᵢ. The final partial pack costs at most 63 unused lanes per static row, so its fractional capacity overhead falls as actual visits accumulate. This leaves a concrete old-backend possibility: a realistic block may populate shared helpers sufficiently without a new transport. It also leaves a real cold-tail concern when large, rarely used bodies remain active. The missing real component visit vector decides which matters; these controls do not.

A purely arithmetic replication of the nested-success count vector gives occupancy 5.729%, 21.549%, 64.533%, 100% at factors 1, 4, 16, 64. These are labeled hypothetical counts only: no extra message, batch, state history or proof was generated. They illustrate the pack geometry, not a block forecast.

Helper chunking is useful only if it increases visits to a **shared checked helper**. If G = k g consists of k genuinely reusable g-row blocks and each source visit calls that same helper k times, the helper pack term becomes g ceil(k n/64), compared with k g ceil(n/64), plus the caller/linking work. Splitting into k different one-visit helpers does not create this gain. Inputs, outputs, carries and resource/call receipts must remain authenticated, and additional tuple/matrix/witness work may offset the pack saving. No such refactor was implemented or assumed here.

## Dataset strategy before deciding the architecture

1. Complete the pinned original-fork host replay first and retain its opcode/depth/native-target/memory evidence. Root and the execution specialist are pursuing the cached RSP block in original order. Host replay validates execution data; its opcode frequencies are not old-RCS component counts. The published pipeline plan separates those gates ([full-block path:54–61](https://github.com/morgana-gpt/zoltraak/blob/a73a1593651f47d4b83c6d19117ed5555f420eaf/IRs/Original-EVM-full-block-path.md#L54-L61)).
2. Use the existing original-RCS Program::run and message-plan jobs for the first real admitted-message prefix, rather than wait for completion of the newer DSL. This still needs actual conformation selection, input assembly and a shared timestamp/resource ledger. The current plan API receives explicit kernel inputs and copy/hash/trie jobs; it is not an automatic reference-trace importer ([message_plan.rs:16–54](https://github.com/morgana-gpt/zoltraak/blob/5c323d422cffab3b07b57d74058781b19355506c/src/programs/evm/message_plan.rs#L16-L54), [execution:69–104](https://github.com/morgana-gpt/zoltraak/blob/5c323d422cffab3b07b57d74058781b19355506c/src/programs/evm/message_plan.rs#L69-L104)). Stop at the exact unsupported semantic/native domain rather than fill advice as authority.
3. Persist component counts from the actual generated and locally validated frames, including pure callees and declaration/trie/resource clients. The existing report already counts frames, witness words, Boolean terms and special calls ([message_witness.rs:151–194](https://github.com/morgana-gpt/zoltraak/blob/5c323d422cffab3b07b57d74058781b19355506c/src/programs/evm/message_witness.rs#L151-L194)). Also export true retained A/B/C row/pack counts before timing; existing counts alone do not provide those. Export complete per-channel matrix support, including packet/native terms, so future M is not just M_bool.
4. Retain per-transaction prefix counts and the aggregate component histogram across the actual block. Add counts geometrically for occupancy analysis only; claiming one authenticated batch additionally requires the real roots, owner/allocator chronology and transaction boundaries. Only then compare old batching/helper granularity with the current transport on that same witness population. Keep execution, WG, validation/key setup, complete proving and verification separate, as the block plan requires ([occupancy boundary:81–85](https://github.com/morgana-gpt/zoltraak/blob/a73a1593651f47d4b83c6d19117ed5555f420eaf/IRs/Original-EVM-full-block-path.md#L81-L85)).

The inspected real corpus contains three Scroll opcode traces (8,101, 14 and 332 steps) and an RSP block-scoped witness. It has no old-RCS component visit vector. The historical inventory’s status strings are retained as recorded, not reinterpreted as current old-RCS opcode coverage. The checked tiny trace used the newer DSL; its visits are not silently substituted for the original backend.

## Reproduction and artifacts

The published extractor reads existing JSON/CSV only and checks frame widths/counts, weighted report totals, program identifiers and the applicable frozen-file hashes. All 50 consumed input paths/hashes, 26 case summaries, cold/heavy buckets and top contributors are in analysis.json; active-components.csv contains every nonzero count and its G/B/M_bool terms, with source and complete-bridge scopes marked separately. No proof/frame payload, executable or build output is included. Full read-only extraction: /home/codex/work/evm-message-proof-artifacts/rcs-real-occupancy-published-v1.

```sh
python3 benchmarks/real-occupancy/analyze.py \
  --artifacts /home/codex/work/evm-message-proof-artifacts \
  --output /home/codex/work/evm-message-proof-artifacts/rcs-real-occupancy-replay
```

This report adds no protocol, compiler, witness-generation or proof implementation. It establishes observed control-case geometry and the next measurement boundary, not that secondary tiling is necessary or unnecessary for a real block.
