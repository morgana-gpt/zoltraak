# Word-chiplet benchmark comparisons

The current matched arithmetic comparison and connected-EVM comparison have different scopes. Both measure complete proving, including primary packing, commitment/OOD, active local protocols, permutation and final WHIR opening. Witness generation and source/key preparation are reported separately. Four native and four Rayon workers and System allocation are used.

The existing dyadic word backends include both tilings. "Direct" means the public maps are composed when opening chiplet claims against the original commitment. Factored direct opens the resulting coefficient functional through the PCS; default direct first uses a dense closing sumcheck. Staged transport authenticates the maps separately. The old Boolean RCS/Rs64 arithmetic control has one tiling. The new repeated-block prototype below uses neither transport tiling in its proving/verifying paths. [Definitions of the dyadic modes](../../IRs/Word-chiplet-opening.md).

## Repeated-block prototype

The [direct repeated-map design](../../IRs/Repeated-block-word-map.md) stores frames consecutively and applies public repeated component-to-chiplet matrices with arbitrary offsets. Verifier time is deliberately allowed to scale with the trace; the public matrix description and proof carry no trace-sized coefficient hints. Existing chiplet relations and the word opening are reused.

The [complete arithmetic and 379-source EVM comparison](results/2026-12-18-repeated-block-comparison/README.md) validates this prototype but shows a prover regression. One million ADDs take 786.91 ms versus 225.06 ms for dyadic factored and 227.03 ms for old Rs64. At 180,232 execution gas, repeated linking takes 817.14 ms versus 417.65 ms for staged. The report preserves all four workload distributions, complete verification costs, phase profiles and unfavorable results. Generic matrix loops, dense terminal-weight preparation and dense opening remain explicit costs. These are new matched measurements, not replacements mixed into earlier tables.

The separate [map-loop follow-up](results/2026-12-18-repeated-map-loop-comparison/README.md) preserves all 60 measured valid/false streams and specializes routing plus trivial field coefficients. Repeated medians are 352.96 ms for few large and 702.89 ms for million ADD, versus fresh factored controls of 117.40 and 220.02 ms. The remaining regression is retained explicitly; no new EVM timing or verifier-succinctness claim follows.

## Current EVM work

Further tuning of the existing tiling modes remains parked. The [real-transaction corpus](https://github.com/morgana-gpt/zoltraak/blob/5d6c7abfdd1d5d49a5b8658d9702cb8abcfe2ee5/IRs/Real-transaction-corpus.md#L15-L38) contains thirty mainnet and three Scroll signed transactions, with pinned source/fork metadata and explicit replay gaps. No real-transaction gas/s is reported yet. The [counted RLP header checkpoint](https://github.com/morgana-gpt/zoltraak/blob/150c6f4afc2dbecd0b2b689886fbce3b1d85ce2b/IRs/Word-DSL-counted-header-data.md#L33-L49) binds the actual data span and byte counts to fee/gas arithmetic in a complete proof. Decoded scalar fields, access-list children, chain/signature/account admission and settlement remain separate.

The later [nonce/gas byte-reader gate](https://github.com/morgana-gpt/zoltraak/blob/2a9815de012eef1b70d24e84021f8f7fdd023a1e/IRs/Word-DSL-nonce-gas-bytes.md#L27-L47) also removes nonce and gas as independent header inputs: actual immutable-byte receipts supply them. Its complete proof and from-Git replay pass, with ten actual false proofs rejected. Fee/value decoding, access-list children/counts, chain/signature/state and transaction admission/settlement remain unfinished. These header gates use the prior word runtime and have no new transport-timing claim.

The [single-tiling compiler prototype](https://github.com/morgana-gpt/zoltraak/blob/12e5f941dfa668c62ceb613da08708c510e791fd/docs/word-single-local.md#L1-L107) connects existing EVM source to the old mixed Rs64 engine and records backend frame expansion. Its stock closing path still ring-switches the whole mixed opening. The alternative raw-word/native-versus-Boolean closure is [preserved as an unbuilt checkpoint](https://github.com/morgana-gpt/zoltraak/blob/9d7116c4ee9c5d38072113654b36eb10510afa70/docs/word-single-tiling-raw-status.md#L1-L18), separately from the repeated-block prototype. None of these experiments changes the default architecture.

## Earlier four-mode arithmetic comparison

The latest run uses one frozen runtime, one warmup and four measured salts per backend, with all four measured order positions balanced.

| Workload | Old Boolean RCS/Rs64 | Factored direct word | Staged word | Fused frontier/T2 |
|---|---:|---:|---:|---:|
| 1,048,576 ADD + same entry receipt | 208.69 ms | 213.84 ms | 335.09 ms | 362.08 ms |
| ADD/AND: few large components | 129.95 ms | 139.44 ms | 178.51 ms | 235.26 ms |
| ADD/AND: many small components | 150.93 ms | 166.03 ms | 176.59 ms | 142.41 ms |
| ADD/AND: skewed visits | 170.27 ms | 425.92 ms | 192.00 ms | 176.68 ms |

[All sixteen cells, ranges, verification times and phase/capacity data](results/2026-12-18-fused-matrix/README.md). The million-ADD old/direct ranges overlap; direct is 2.5% slower in median in this run. Fused improves fragmented fixtures but regresses homogeneous ones. Skewed fused remains 3.8% above old in median, with overlapping ranges. Four-sample ranges are descriptive, not confidence intervals or a general parity claim.

All 80 sampled complete proofs verify, sixteen traced repeats preserve bytes and 44 actual generated false proofs reject. Thirty-six old/direct/staged mixed streams also match the earlier runtime exactly. These are arithmetic bags with the same public receipt, not EVM or signed-transaction execution. The mixed conditions always have 262,144 ADD and 262,144 AND invocations with 128 declared source components per family.

The [fused-mode gate](results/2026-12-18-fused-transport-full/README.md) separately checks the exact routed coefficient MLE, whole mixed local targets, both full-E permutation lanes and the mandatory matrix/T1/PCS suffix, including a zero-coefficient terminal corruption. It changes no default. Its first implementation still materializes both E128 image and coefficient prefixes; the homogeneous coefficient stage is the current measured optimization target. No public auto-planner or witness-sized verifier hint is adopted.

The subsequent [paired global-block comparison](results/2026-12-18-fused-global-blocks-comparison/README.md) isolates the fused coefficient producer on the checked BE runtime. Its complete-proving medians improve from 220.21 to 189.81 ms (few large), 161.63 to 139.44 ms (many small), 182.37 to 172.50 ms (skewed) and 326.37 to 298.84 ms (million ADD). This fixes the earlier per-row scheduler's fragmented-case regression. Several ranges overlap and some salts regress; the whole-proof difference is not all assigned to coefficient construction. These are separate paired measurements, not replacement cells for the four-mode table above. Factored direct still has the fastest measured homogeneous word result, 213.84 ms; it includes secondary tiling. The global kernel is integrated into the opt-in fused path, with no transport default change.

## Connected EVM execution

The earlier [374-source comparison](results/2026-12-18-connected-evm-current-374/README.md) uses the combined native witness generator/global coefficient kernel and retains seventeen declared, unvisited BE source bodies. At 4,096 iterations (180,232 execution gas), complete proving medians are 517.01 / 500.23 / 418.90 / 555.00 ms for default direct / factored direct / staged / fused. Separate witness generation is 572.59 ms. All eighty samples verify, sixteen diagnostic streams are exact, and 48 actual generated false proofs reject. The 3,072-iteration factored result remains unfavorable at 773.29 ms. These measurements remain separate from the new 379-source repeated-block comparison above.

[The connected-EVM comparison](results/2026-12-18-connected-evm-timings/README.md) executes actual arithmetic/stack/PUSH/JUMPI bytecode and one linked control/history chain, with all 344 source bodies declared and twelve visited. It measures default direct, factored direct, staged and fused word transport at 1,024/2,048/3,072/4,096 loop iterations. All 80 sampled complete proofs verify, and each four-mode measured order is balanced.

At 4,096 iterations, or 180,232 execution gas, staged proves in 412.39 ms and verifies in 45.60 ms. Witness generation separately takes 796.50 ms in median. Factored direct verifies faster but has a substantial non-power-of-two proving regression; the report retains its unfavorable 3,072-iteration result. The [execution/control gate](results/2026-12-18-connected-evm-loop/README.md) also rejects 27 actual false proofs. These comparisons fix admitted initial/final execution-resource snapshots; they do not include signed transaction admission, code/state-root authentication, storage or full-block validation, and contain no old-RCS EVM baseline.

The later [paired witness-generation experiment](../../IRs/Word-DSL-witness-generation.md) retains the same 4,096-iteration fixture and all its checks, but uses native host field arithmetic. Complete generation decreases from 786.09 to 565.09 ms in median. Frames, resource tuples and complete positive/negative proof streams are byte-identical. This is a generation improvement, not another cell in the earlier prover table or a prover speedup claim. The [connected SHA3/sponge gate](../../IRs/Word-DSL-sha3-sponge.md) additionally establishes actual memory-to-digest execution; it contains no timing comparison.

The [combined runtime checkpoint](integrated-runtime-validation.json) builds the accepted host-generation and global-block changes together with the 374-body source catalogue. Its dense coefficient oracle passes; 63 generic fused, 20 short and four large staged, 18 BE and twelve old LE/side-17 proof streams are preserved. The actual SHA3 and loader-to-CALL reports, including generated false-proof controls, reproduce against this combined runtime. This is compatibility evidence; new complete-EVM timing measurements must retain this runtime and source inventory explicitly.

## Earlier reports

The previous homogeneous [211.04 / 205.57 ms pair](results/2026-12-18-combined-preallocation/README.md) had one warmup and three measured salts. Its ranges also overlap. It remains a valid historical measurement; use the balanced four-mode run above for the latest matched numbers.

The [nine-cell matrix](results/2026-12-18-mixed-matrix/README.md) measured old/direct/staged skew at 171.63 / 406.79 / 196.89 ms. The earlier [staged pair](results/2026-12-18-mixed-add-and-staged/README.md) measured 424.67 / 218.59 ms before the frontier cache, while the [original mixed study](results/2026-12-18-mixed-add-and/README.md) established the composed skew regression. The [frontier kernel](results/2026-12-18-frontier-kernel/README.md) preserves keys and streams while sharing exact prefixes and parallelizing independent weights. These are separate experiments, not additional cells or additive gains.

Earlier attribution is retained for [packed-primary images](results/2026-12-18-packed-images/README.md), [factored cubic arithmetic](results/2026-12-18-factored-cubic/README.md), [their combination](results/2026-12-18-combined-images-cubic/README.md), and [row-grain/resize diagnostics](results/2026-12-18-row-grain-fold/README.md). Their individual improvements must not be summed into one speedup.
