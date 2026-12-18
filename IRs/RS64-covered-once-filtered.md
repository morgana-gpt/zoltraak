# Filtered IOP diagnostic follow-up

The ten-call follow-up passed: all eight salt-1 complete proof hashes and source-frame hashes exactly match the initial paired run, with unchanged metadata and expected rejection. Only three span paths per filtered call were captured: commitment, PCS and its nested RingSwitch. Both children exited successfully and were reaped.

| Pattern/backend | Untraced single wall | Filtered single wall | IOP API cut | Ring-inclusive IOP cut |
|---|---:|---:|---:|---:|
| Zero / stock | 959.823 ms | 977.807 ms | 949.560 ms | 949.694 ms |
| Zero / repeated | 105.143 ms | 106.266 ms | 90.957 ms | 91.560 ms |
| Dense / stock | 1,220.628 ms | 1,212.669 ms | 1,188.569 ms | 1,190.272 ms |
| Dense / repeated | 109.533 ms | 109.595 ms | 90.936 ms | 91.605 ms |

These are **single observations, not new medians**. Filtered-minus-untraced differences were +17.984/−7.959 ms for stock and +1.123/+0.063 ms for repeated. The negative old difference remains visible as timing noise. The latest filtered walls of about 106/110 ms are close to their untraced observations, whereas the earlier full tracing walls were about 184/187 ms. The original full-producer medians remain **941.391/1,205.081 ms stock versus 109.250/110.616 ms repeated**; this follow-up does not replace them.

For the zero pattern, stock commitment/PCS were 1.093/27.153 ms and repeated 1.092/14.218 ms. For dense, stock was 1.110/22.990 ms and repeated 1.073/17.587 ms. All cuts use the whole, commitment and PCS from the same filtered call. The nested RingSwitch addbacks were 0.133/1.703 ms stock and 0.604/0.669 ms repeated. Initial OOD, maps, local Phi, source projection/packing and cleanup remain inside the inclusive IOP cut.

Coverage stays **397 ordinary bodies once with 18 inactive crypto interfaces** in the original 415-slot directory. Frames remain intentionally invalid, so these are producer-cost probes rather than valid EVM execution or gas/transaction throughput measurements. No source, key, witness, library or proof semantics changed. No parameter grid or extra producer call was run.

Compact results and exact paths/proof/source/runtime hashes are in `benchmarks/word-chiplets/results/2026-12-18-covered-once-filtered/`. Raw data is separate from the initial evidence at `/home/codex/work/evm-message-proof-artifacts/word-chiplets/covered-once-filtered-v1`. The [published whitelist](https://github.com/morgana-gpt/zoltraak/blob/0d65d6b8a7b0f32df0890b7c2acc926d88efbd6b/benchmarks/word-chiplets/covered_once_filtered_profile.rs#L5-L25) and controller are pinned by complete source-file hashes; original paired results remain at their original commit.

This follow-up leaves the published paired benchmark and its evidence unchanged. It measures only the commitment, PCS and nested RingSwitch spans needed for the same-boundary inclusive IOP cut. Frozen libraries, source objects, actual original request/base frames, source metadata and reference proof hashes remain identical.

The wrapper overrides both `register_callsite` and `enabled`: every non-whitelisted callsite returns `Interest::never`, so repeated-adjoint per-block spans do not create IDs, collect fields or touch the Profile mutex. Allowed names are the two old commitment/PCS roots, the two latest commitment/PCS roots, and `Ring switch`. The original full-profile helper is only a sink for those selected spans. Prover arithmetic, transcript and verifier are unchanged in the copied benchmark drivers.

The small follow-up has ten producer calls: one excluded zero warmup per backend, then one untraced and one filtered salt-1 call for each pattern/backend. All eight salt-1 calls must equal the initial paired run's complete proof hashes and source-frame hashes, and all reject as before. This is an overhead sanity check and four low-overhead same-repetition diagnostics, not new medians or a benchmark grid.

Old IOP is D minus its exact commitment root and PCS root. Latest IOP is D minus its exact base-commitment root and same-call `opening.pcs_opening_ms`. The optional ring-inclusive cut adds back only the exact RingSwitch span nested within PCS. Initial OOD, all maps, projection/packing, local Phi and cleanup remain inside the inclusive cut. Intentionally uncaptured work is not called an unspanned residual. No original timing table will be overwritten.
