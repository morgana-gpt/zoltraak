# Old Rs64 without chiplet T2 versus best current word T2 path

On one exact frozen current runtime, **old Rs64 without chiplet T2 takes 207.34 ms**, while the **best current word path, using direct factored opening, takes 268.65 ms** for 1,048,576 nonoverflowing u64 additions plus the same entry receipt. These are medians of three fresh salted proofs after one warmup: a 61.31 ms gap (29.6%).

| Complete proof | Prover ms, median [min, max] | Verifier ms, median |
|---|---:|---:|
| Old Rs64 R1CS without chiplet T2 | 207.34 [200.60, 220.19] | 4.56 |
| Word chiplets with T2, direct factored opening | 268.65 [251.89, 321.00] | 4.47 |

This compares the full protocols, including packing, commitment/OOD, arithmetic, the matching public nonce receipt and final WHIR opening. Both use the same frozen library, System allocator, four native and four Rayon workers, rate/security/grinding settings and identical generated inputs per salt. Source/key preparation and witness generation are outside the prover timer. The word fixture uses the actual full-word initial residual a XOR b XOR sum and a literal outgoing zero; it does not zero the residual carrier. This is an isolated arithmetic batch, not an EVM execution benchmark.

All eight sampled complete proofs verify. Both additional traced proofs are byte-identical to their measured salt-1 proofs and the retained old/direct anchors. Both generated complete false-result proofs reject. No proof stage was skipped. No runtime source instrumentation or protocol/key change was required; only the driver adds trace scopes. A compile-only preflight missed the retained fixture's verifier-crate link alias and was fixed before any proof execution.

## Separate byte-identical trace pair

The diagnostic executions take 220.07 ms old and 264.76 ms word, a **44.69 ms diagnostic gap**. This is not the 61.31 ms difference between sampled medians. The following rows reconcile that one actual pair, including its remaining outer work; they are not a sum of independent stage medians.

| Diagnostic scope | Old Rs64 ms | Word direct ms | Difference ms |
|---|---:|---:|---:|
| Primary packing | 11.57 | 16.18 | +4.61 |
| Old scatter/maps vs fused word M plus T2 data generation | 3.24 | 20.18 | +16.94 |
| Commitment preparation, commitment and OOD | 45.74 | 67.16 | +21.42 |
| Local reduction including normalization | 43.21 | 74.64 | +31.43 |
| Old universal contraction plus initial tiling vs direct descriptor and batching | 24.83 | 0.07 | -24.76 |
| Final opening | 90.32 | 86.45 | -3.86 |
| Remaining outer work | 1.16 | 0.08 | -1.08 |

The fused word data-generation scope includes matrix evaluation and secondary scattering. It is **not a measurement of T2 alone**. Old scatter generates Boolean R1CS operands; word scatter generates five original word ports and then local Add constructs its transformed operands. Likewise old contraction/initial tiling and the word composed descriptor have different internal boundaries. The final opening includes its own cleanup.

The local evidence is more specific:

| Diagnostic local scope | Old Rs64 ms | Word direct ms |
|---|---:|---:|
| RS64 message | 16.09 | 15.96 |
| RS64 field fold | 3.22 | 3.47 |
| Fresh full cubic table preparation | Included in row-wise responses | 14.31 |
| Cubic responses | 14.80 | 10.94 |
| Cubic binds | 3.18 | 11.52 |
| Raw-port normalization | 4.96 | 7.03 |
| Additional packed Add operand construction | Included in old scatter | 3.20 |

Thus the same-message RS64 kernel is close. Word cubic table preparation plus responses/binds takes 36.78 ms versus 17.98 ms for old responses/binds: about 18.80 ms extra in this trace. The word arithmetic span also has 7.03 ms of exclusive work outside its named child spans; that includes setup/drop scope and is not assigned to one cause. The local Phi grind/construction and claim construction total roughly 0.46 ms; the old Phi operation occurs at its later mixed-opening boundary.

Word commitment/OOD takes 67.16 ms, while its traced NTT and OOD take 46.07 and 0.67 ms. About 20.43 ms lies outside those child spans. The source constructs/copies/resizes a second word stack, but this trace does not isolate that work. It would be incorrect to attribute this remainder definitively to copying, grinding or T2. Existing old commitment/OOD spans take 45.74 ms. The actual final openings are 90.32 ms old and 86.45 ms word, so they are not the dominant adverse difference in this pair.

## Concrete next elimination

Keep the word cubic weight tensor shared instead of copying/folding a weight alongside every record. At N = 2^20 its exact form is w(i) = inner[i mod 128] · eq(q_high,floor(i/128)), with seven fixed low coordinates and 13 random high coordinates. The low basis weights factor into seven known affine leaf pairs; they are not fresh random equality weights. No packing axis or challenge order needs to change.

The current implementation holds 48 MiB of folded triples, then allocates/writes a separate 64 MiB [weight,a,b,c] table and drops the old triples. It subsequently folds four fields per record. A factored state can retain the triples, bind only a/b/c, update public affine factors once per round and return the same full cubic polynomial. This targets the 14.31 ms materialization and unnecessary weight-column work. Internal Gruen reconstruction must use the generally nonzero running RS64 claim, handle a zero leaf without division, and expand to the existing four coefficients before serialization. See [the exact candidate boundary](../../../../docs/word-chiplets-factored-add-round-plan.md).

After that bounded change, the separately measured 20.18 ms fused M/T2 data generation remains a second target: it currently walks heap-allocated source frames sequentially despite already having a compact primary word table. Reusing aligned packed primary slices and public identity/XOR/constant row forms is a separate implementation proposal, not an improvement measured here. The unassigned commitment-preparation remainder likewise needs a dedicated span before a claimed fix.

The global primary/PCS geometry matches: 3,145,729 logical words, 3,211,264 written words (49 lanes), and 4,194,304 commitment-domain words. The word images have 5,242,882 live and 5,242,903 padded words: only 21 extra. Its direct opening has three additive maps in one group and no preliminary full-primary product sumcheck. The combined process peak RSS is 443.19 MiB; this single-process maximum cannot be split into per-backend RSS measurements.

Source: [current word arithmetic/materialization](https://github.com/morgana-gpt/zoltraak/blob/662f894f4f5d15e6a8b65d6d8451178a6a8e4e67/src/word_chiplets/and64.rs#L185-L229), [four-field response/bind loop](https://github.com/morgana-gpt/zoltraak/blob/662f894f4f5d15e6a8b65d6d8451178a6a8e4e67/src/word_chiplets/and64.rs#L273-L320), [old row scratch](https://github.com/morgana-gpt/zoltraak/blob/662f894f4f5d15e6a8b65d6d8451178a6a8e4e67/src/verifier/prover/cubic.rs#L150-L180), [fused matrix/scatter](https://github.com/morgana-gpt/zoltraak/blob/662f894f4f5d15e6a8b65d6d8451178a6a8e4e67/src/word_chiplets/dyadic.rs#L128-L152).

`report.json` retains every sample and nested inclusive/exclusive trace; `spans.csv` is the flattened trace; `summary.json` contains the extraction and exact diagnostic reconciliation. `manifest.json` binds the frozen library hashes, commands, anchors and eight proof hashes. No optimization has been implemented in this task. Frozen artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/add-attribution-v1`.
