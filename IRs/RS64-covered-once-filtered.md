# Filtered IOP diagnostic follow-up

This follow-up leaves the published paired benchmark and its evidence unchanged. It measures only the commitment, PCS and nested RingSwitch spans needed for the same-boundary inclusive IOP cut. Frozen libraries, source objects, actual original request/base frames, source metadata and reference proof hashes remain identical.

The wrapper overrides both `register_callsite` and `enabled`: every non-whitelisted callsite returns `Interest::never`, so repeated-adjoint per-block spans do not create IDs, collect fields or touch the Profile mutex. Allowed names are the two old commitment/PCS roots, the two latest commitment/PCS roots, and `Ring switch`. The original full-profile helper is only a sink for those selected spans. Prover arithmetic, transcript and verifier are unchanged in the copied benchmark drivers.

The small follow-up has ten producer calls: one excluded zero warmup per backend, then one untraced and one filtered salt-1 call for each pattern/backend. All eight salt-1 calls must equal the initial paired run's complete proof hashes and source-frame hashes, and all reject as before. This is an overhead sanity check and four low-overhead same-repetition diagnostics, not new medians or a benchmark grid.

Old IOP is D minus its exact commitment root and PCS root. Latest IOP is D minus its exact base-commitment root and same-call `opening.pcs_opening_ms`. The optional ring-inclusive cut adds back only the exact RingSwitch span nested within PCS. Initial OOD, all maps, projection/packing, local Phi and cleanup remain inside the inclusive cut. Intentionally uncaptured work is not called an unspanned residual. No original timing table will be overwritten.
