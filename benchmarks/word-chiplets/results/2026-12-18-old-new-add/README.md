# Matched old RCS and word-backend addition proofs

The result is mixed: the word backend is faster at 4,096 additions, but slower at 65,536 additions. This first matched experiment does not establish an overall improvement over the existing RCS backend.

| Additions | Old v14 Boolean/Rs64 prover | Word Add64 + permutation prover | Word relative to old | Old / word verifier |
|---:|---:|---:|---:|---:|
| 4,096 | 24.51 ms [21.66–33.64] | 13.81 ms [13.48–16.46] | 1.78× faster | 3.16 / 3.70 ms |
| 65,536 | 39.59 ms [32.08–50.27] | 54.93 ms [49.29–58.26] | 1.39× slower | 3.62 / 4.14 ms |

Values are medians of three complete accepted proofs; brackets give the observed range. The large-batch regression must remain visible. Three repetitions, with substantial proving variance, do not provide statistical confidence intervals or justify extrapolation to EVM workloads.

## What is matched

Both backends prove the relation a + b = sum without u64 overflow on the same N private rows [a,b,sum]. A separate one-word entry component binds the same public nonce `0xfedcba9876543210`. Each has exactly 3N+1 logical primary words. All rows and the public nonce are identical within every paired run; all private rows change with the same deterministic salt across repetitions. The scalar fixture generator samples a full-width a and chooses b in 0..=u64::MAX-a, then computes the checked sum.

The old worker uses the existing [Builder::assert_add(...,64)](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/dsl/mod.rs#L646-L672), with three witness words and no carry-vector witness. Its circuit has 64 Boolean carry products and one initial-carry linear row, hence 65 live Boolean rows and 128 logical row slots in the normal RCS row domain. The old entry uses the existing word-frame receipt path. Its tautological native zero row adds no logical condition.

The new worker uses the single Add64 primitive with [a,b,sum,outgoing,initial_residual] images. The source matrix supplies outgoing = 0 and initial_residual = a XOR b XOR sum. Thus its 64 carry products plus one linear low-bit check impose the same nonoverflowing relation. The three primary words are unchanged; the two extra images are derived/constant values, not extra primary witness words.

Both include the exact entry tuple [0,1,nonce]: old component ID 1 receives it through the ordinary entry receipt; new SchemaId(0), arity 1 encodes those same three words. The public boundary supplies one send and the private entry supplies one receive. No per-addition call/resource traffic is present in either program. This is a batch constraint experiment with an authenticated entry receipt, not a rooted call-tree or EVM execution benchmark.

Both proof paths include primary packing, commitment and OOD, arithmetic checks, actual permutation matching, final opening and WHIR verification. Old timing is pack_frames followed by prove_owned, transferring the packed buffer through the existing ownership API. New timing is the outer WordProgram::prove call, which includes packing internally. Full verification is timed separately; it calls the complete public verifier in each backend. Key construction and synthetic witness construction are outside the proving timer.

## Execution and security settings

Both backends are linked into the same driver from the exact same frozen rcs library at runtime source `829fda7e31cf7ec08c0e99d3152fb747b1ce71c3`. Rlib SHA-256 is `d9b8935eb155d7f5604a8bc9915cb9918cd274bd1568b9165555a6c3b7241c79`. The driver source is [old_new_add.rs](../../old_new_add.rs); exact build/linkage hashes are in [build-manifest.json](build-manifest.json). The runtime source was verified published through experimental branch head `9317f30aeb98bbab37af083721ed0f19e8898622`.

The machine is an AMD EPYC 7443P with 24 physical cores / 48 logical CPUs. This run uses the System allocator, four observed native workers and four observed Rayon workers, with RAYON_NUM_THREADS=4. Other agents held native checks, builds and benchmarks during the exclusive run. Each backend/count pair has one warmup plus three measured repetitions; backend order alternates by round. The frozen source is not modified by this experiment.

Both use the same pinned 64-bit word field and 128-bit extension challenge field, WHIR log inverse rate 1, minimum stacked log 16, initial folding factor 6, OOD grinding parameter 15 and batch grinding parameter 13. Protocol-specific sumcheck/grinding schedules still differ: these are two complete protocols with matching security settings, not identical transcripts. The one-receipt fingerprint degree is 1 in both. The old bus is embedded in its global instance/component domain; the new secondary layout compacts the receipt to one leaf. That is a backend layout difference, not omitted permutation work.

All 16 complete valid proofs accepted: four warmups and twelve measured proofs. Eight generated malformed proofs were rejected: changed sum and changed entry nonce, in both backends at both sizes. The separate 64-row smoke also passed; its timings are not included in the table.

## Sizes and collected phase timings

| Additions | Logical primary, both | Committed lane capacity, both | New live images | New padded images |
|---:|---:|---:|---:|---:|
| 4,096 | 12,289 words / 98,312 bytes | 13,312 words / 106,496 bytes | 20,482 words / 163,856 bytes | 20,503 words / 164,024 bytes |
| 65,536 | 196,609 words / 1,572,872 bytes | 200,704 words / 1,605,632 bytes | 327,682 words / 2,621,456 bytes | 327,703 words / 2,621,624 bytes |

The shared commitment shapes are stack log 16 with 13 lanes of 1,024 words at the smaller size, and stack log 18 with 49 lanes of 4,096 words at the larger size. New live images are exactly 5N+2 words: five addition ports per row and the entry's paired fingerprint. Padded images are 5N+23 words, including one zero cell per port for the seven unused registry signatures. This is derived from the frozen public layout/registry, not a peak-memory measurement.

The old backend has 3×65×N logical Boolean operand values for its addition ABC maps, equivalent to 99,840 / 1,597,440 bytes if packed densely into bits. This logical packed-bit equivalent is not a measured resident allocation or a complete old prover-memory accounting. It is not directly interchangeable with the new K-word image measure.

The retained stage split is:

| Additions | Old packing | Old proving after packing | Old complete prover | New complete prover |
|---:|---:|---:|---:|---:|
| 4,096 | 0.043 ms | 24.479 ms | 24.514 ms | 13.808 ms |
| 65,536 | 0.526 ms | 39.064 ms | 39.590 ms | 54.932 ms |

The new driver called [prove](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/word_chiplets/protocol.rs#L266-L269), whose wrapper discards the internal profile. New local-check, weights/transpose, sumcheck and PCS stage timings were therefore not retained in this matched run. Old local/transpose/opening subdivisions were also not collected. A later [bounded diagnostic](diagnostic/README.md) retains those new phase samples at one fixed salt and checks identical complete proof bytes; it leaves every comparison median above unchanged. Medians of separate old phases need not sum exactly to the total median.

Median proof sizes are old/new 84,721 / 85,776 bytes at 4,096 additions and 169,529 / 164,672 bytes at 65,536. Synthetic witness construction, including checksumming, has median 0.148 / 2.218 ms for the two sizes and is shared by both backends. Single key-construction observations, source plus prepared key, are old/new 1.302 / 0.024 ms and 1.068 / 0.019 ms respectively. These key values are not repeated medians; the old count-independent key could be reused across sizes. They exclude reporting serialization.

## Reproduction and retained evidence

The runner freezes all exact Cargo-reported rlibs and proc-macro shared libraries before compiling the paired driver. The command was:

```text
python3 benchmarks/word-chiplets/old_new_add_run.py <new-output-directory> --frozen-dir /home/codex/work/evm-message-proof-artifacts/word-chiplets/word-permutation --manifest manifest.json --expected-source 829fda7e31cf7ec08c0e99d3152fb747b1ce71c3 --cargo-json /home/codex/work/lean-agents/word-chiplets/.local/word-permutation-build.jsonl
```

Run [old_new_add_summary.py](../../old_new_add_summary.py) on the measured directory to revalidate paired inputs, counts, accepted proofs, rejection controls and summary statistics. [raw-report.json](raw-report.json) contains every observation and both source descriptions. [measured-runs.csv](measured-runs.csv) contains the measured proof rows; [summary.json](summary.json) includes ranges, key data and shared commitment/security settings. [evidence.json](evidence.json) hashes the raw records and four retained first-measured proof files. Build products and proof binaries remain outside Git under `/home/codex/work/evm-message-proof-artifacts/word-chiplets/old-new-add-v1/`.

No full EVM, Keccak, BigMul, gas throughput, peak memory or general old/new speedup was measured. No optimization cycle or broad timing rerun was started after observing the regression; the separate fixed-proof diagnostic is labeled explicitly.

The [paired stage diagnostic](paired-trace/README.md) subsequently checked the padding hypothesis against unchanged, byte-identical proofs. The [independent geometry audit](padding-audit.json) additionally reconstructs the old physical word count from its saved bit/word tiles and reads its actual trailing lane count. Primary/PCS sizes agree; the principal measured excess is the new dense coefficient construction and full-primary closing reduction. These later diagnostics do not replace the original timing medians above.
