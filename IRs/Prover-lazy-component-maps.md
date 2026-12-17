# Lazy static linear maps by component

This isolated prover-runtime candidate prepares each component's static linear maps on first access. Previously, the first scatter compiled maps for the entire key even though its jobs consumed only requested components. The private cache now holds one OnceLock per component. There is no public option, declared-program change, key/serialization change, verifier-equation change or protocol-parameter change. The [actual cold/warm runtime report](Prover-lazy-component-maps-runtime.md) records 52 accepted proofs/changed-statement rejections and all 26 exact proof pairs, retaining mixed warm results. Main integration remains a parent decision/check.

The source base is final integrated `1bb30176777c0132a928adb5bb238407be60c51b`; the candidate core is `f5a0db850380963e807107a6d73152caa1002ab4`. Only `tables.rs` and `layer.rs` change. Boolean level evaluation, guarded common-row scheduling, graph support normalization and all other prover kernels retain their final integrated source.

## What a map represents

For a fixed component, channel and row, a static map represents an affine expression F(x) = a + Σᵢ wᵢxᵢ over the existing field basis. The component layout determines whether an input column is a bit, a native word, or part of a mixed frame. Map compilation selects the existing Boolean/native/tuple/mixed representation and may prepare coefficient lookup tables. Constants, column indices, coefficients and these tables depend only on the validated key, not instance counts, witness values or transcript challenges.

Let S be the existing normalized support in component/channel/row/column order, and S_c its cached interval for component c. The former whole-key scan appends exactly the elements of S_c to c's row accumulators. Iterating S_c directly gives the same row lengths, affine constants and ordered term vectors. The unchanged deterministic Map compiler therefore produces the same static maps. This applies to every component, including an empty interval, independently of an active-mask assumption. The [per-component compiler and accessor](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L225-L263) use precisely `key.prover_support().component(c)`.

The original [whole-key eager compiler](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L264-L304) remains test-only as an independent oracle. The Map representation/compiler/apply code and the fingerprint arithmetic body mechanically match the base byte for byte; their hashes are recorded in the build manifest. Fingerprints now receive the already selected ComponentMaps object rather than resolving a component inside the arithmetic body.

## Access paths and ownership

The cache is private to its immutable Verifier key and derives entries solely from validated normalized support. It is not serialized, supplied externally, or stored in a mutable public Program. Static field coefficients and coefficient tables are cached; current Part inputs, counts, challenges, gamma/beta values and output arrays are never retained.

[Scatter](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L413-L440) obtains a component's map through the lazy accessor when allocating its existing nonempty channel rows. Its source-column scatter and component/channel/row job order are unchanged. Zero-count components retain empty Parts and do not force map compilation.

[Bus fingerprinting](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/layer.rs#L273-L317) initializes the directory independently and obtains maps through that same accessor. It does not assume scatter prepared every map. Channels 6/7 can therefore initialize the correct component on first access, including later workloads with different component selections.

Concurrent requests use the component's OnceLock. First access on a deserialized key may also initialize the existing whole-key support cache. Its construction does not call map preparation, so there is no reverse lock dependency. Support expansion, row compilation and packed coefficient-table constructors contain no pool dispatch; first access inside an existing worker cannot introduce nested dispatch. The initialized map is immutable and later requests reuse only static data.

This changes materialization, not the proof relation. Inactive matrix recovery still evaluates all values required by the existing verifier equations. It is separate from the unimplemented active-matrix protocol proposal and does not discard inactive polynomials.

## Exact validation

The [changing-workload oracle](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L725-L810) passed for bit, word, mixed and empty components. It checks exact static map variants/constants/ordered columns and terms, weighted-table basis outputs, actual source scatter and channel values, both fingerprint sides, row offsets, missing prefixes, odd tails and changing component masks. It also verifies program bytes/identity and graph reload. Requested first worker access on a reloaded key with empty support/map caches actually executed and passed; the final unit log contains its explicit marker.

The [current full-key oracle](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L812-L833) passed across every one of the unchanged 998 components. It compares exact map kinds, row/channel lengths, constants, ordered terms and all weighted-basis coefficients against eager compilation. The directory starts with zero prepared maps, prepares exactly the original statement's 120 visited components, and reaches all 998 after reverse-order requests. A component absent from the first workload remains available for a later request. The [independent affine fingerprint oracle](https://github.com/morgana-gpt/zoltraak/blob/f5a0db850380963e807107a6d73152caa1002ab4/src/verifier/prover/tables.rs#L834-L909) also passes.

Native TOOL release build, final native all-target compilation, generic no-prover library compilation and generic prover-without-BitZ compilation passed. Runtime uses TOOL lock SHA256 `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`; root checks use distinct lock `c2c59ca0b3b3fe23e31f3325705e8aa35ac25b35c6973c108d1531f5ad76580b`. The first unit compile was paused/resumed to preserve the parent's quiet timing window. An added required worker-reload case was recompiled and observed explicitly; its coverage is not inferred from the earlier pass. Compilation elapsed times are not proving benchmarks.

These are compiler/static-map/value checks. No proof, independent proof-verifier invocation or timed proof campaign was run by this child. Parent proof acceptance, changed-statement rejection and exact byte comparisons are still required before adoption.

The independent [pinned source review](data/lazy-component-maps/independent-source-review.md), SHA256 `a5bec917994696de283550376a7d9f43a84e3552b48fe8a324ad6054f21f2747`, found no blocker. It confirms same-key cache authority, exact normalized order/fingerprint semantics, acyclic component-to-support initialization and no transitive pool dispatch. The reviewer ran no build, oracle or proof. Its pinned snapshot/manifest are retained alongside the review.

## Frozen comparison

Both probe sources and support files are byte-identical to the final integrated harnesses, with no caller edits for this cache change. Their existing `RCS_BOOLEAN_MATRIX_EVALUATION` option must be set to `parallel` to match the previous EVM comparison; their generic default remains selected-root evaluation. The maintained EVM CLI inherits its existing ParallelLevels default from the base. Use the same profile, source/key, claims, parameters and thread settings in both arms.

| Frozen artifact | SHA256 |
| --- | --- |
| Original-workload harness | `f6c6a178b733d93d93edf822d4b213284c5f596e99a06a4fd39f148a3e57996f` |
| Generic-gas harness | `3b756576a8e278db3715dcf25cec51c11ea90f79b9ff6c93a3432d76c2d30213` |
| Maintained native EVM CLI | `b221fea30889ea8fcb8410e737d2a978203831a5918c85a51e5397cf3b8fc41d` |
| Native runtime library | `7ef501868f72f5c16ed4adc2d95f0e1f636ca77e492439e799f01ef9f35e1fe6` |

The [build/link manifest](data/lazy-component-maps/build.json), [validation summary](data/lazy-component-maps/validation.json), [full-key static-map result](data/lazy-component-maps/full-key-maps.json), [feature checks](data/lazy-component-maps/feature-checks.json) and [check log hashes/results](data/lazy-component-maps/check-logs.json) preserve provenance. Generated binaries, libraries and witnesses remain on HDD and are not committed. Prior frozen artifacts are untouched.

Cold first-proof map initialization and warm proof work must be reported separately. This candidate does not remove source/key graph compilation or preparation, and does not claim a speedup before actual measurement.
