# Compatible ADD source-column grouping: exact gate

The ADD-only grouping implementation passes its independent coefficient/constant oracle, complete existing proof suite and verifier-feature check. **No timing or adoption claim is made here.** The production leaf is `d9c41742befb436ee9b501c5d5661275b6661b4c`; the actual compiled source is `376a3ce902e8df2a223516717d11df25ca85b7fc`. The corrected oracle/reproducer source is `d053f5373d2c9436f527d1a0f67bf9b6e0c37e2f`.

The [helper](https://github.com/morgana-gpt/zoltraak/blob/376a3ce902e8df2a223516717d11df25ca85b7fc/src/word_chiplets/bit_bridge.rs#L144-L163) combines only identical full points and original RingMaps, updating BOTH input scales and all 64 derived coefficients. The [planner](https://github.com/morgana-gpt/zoltraak/blob/376a3ce902e8df2a223516717d11df25ca85b7fc/src/word_chiplets/repeated_column_groups.rs#L24-L141) also requires five ADD ports, one additive term per port, identical full outer batch and canonical unit coefficients. It reuses equal combination signatures and selects only when generated functions strictly decrease. Nonunit coefficients, ordinary terms, different kernels/batches, fanout regressions and over-budget descriptions retain the existing row stream.

The 4,096-nonzero limit is an **optional planning budget**, never a program-admission limit. Existing complete term/map admission still runs before elision or grouping. All affine constants are charged once per ORIGINAL row/term, with K constants and outer batches outside Phi; see the [constant pass before grouping](https://github.com/morgana-gpt/zoltraak/blob/376a3ce902e8df2a223516717d11df25ca85b7fc/src/word_chiplets/repeated_adjoint.rs#L283-L318). Whole local targets, counts, key/domain, challenges, every Keccak port/midpoint, paired-K permutation lanes and the closing protocol remain unchanged. The unsuccessful fold experiment is not merged into this candidate.

| Gate | Result |
| --- | ---: |
| Independent dense coefficient/constant cases, native AND portable | 58 each |
| Helper stored-state and off-cube MLE checks | 45 each |
| Explicit fallback cases | 9 each |
| Malformed terms rejected despite all-zero rows | 3 each |
| Existing complete repeated proofs / generated false proofs | 28 accepted / 14 rejected |
| Malformed / cross-mode / incompatible-selector / changed-key controls | 100 / 2 / 5 / 4 rejected |
| Retained repeated valid/false streams against frozen 6e | All 42 byte-identical |
| Retained staged short / large / legacy anchors | 20 / 4 / 2 byte-identical |
| Retained fused / BE / LE and side-17 streams | 63 / 18 / 12 byte-identical |
| Verifier-only consumer feature check | Passed, 7.72 seconds |

The [independent reference](https://github.com/morgana-gpt/zoltraak/blob/d053f5373d2c9436f527d1a0f67bf9b6e0c37e2f/benchmarks/word-chiplets/column_grouping_check.rs#L1-L398) accumulates every original row and port weight at each live Boolean address. It does not call the signature planner. Coverage includes equal/cancelling input scales, arbitrary E-valued points and batches, zero/identity/nonlinear Phi, nonunit fallbacks, constants charged once, two image intervals feeding the same source sequence, extra high selectors, zero/odd counts, scratch boundaries, signature reuse, fanout refusal and a genuine over-budget 2→1 opportunity. Helper checks compare the stored derived coefficients and the off-cube MLE, not merely generated range values.

Root review found two oracle-only setup mistakes before execution: the initial zero-width fixture had a gapped nonzero source domain, and the initial budget fixture failed an earlier two-function eligibility guard. Both were corrected and committed before the successful runs. No production logic changed for those fixes. The [actual-source reproducer](https://github.com/morgana-gpt/zoltraak/blob/d053f5373d2c9436f527d1a0f67bf9b6e0c37e2f/benchmarks/word-chiplets/column_grouping_check_run.py#L1-L116) includes the candidate bridge/adjoint modules, the actual ImageTerm declaration and scalar-product body against frozen libraries.

The existing real-carry reused-source proof selects grouping: five functions become four, with a recorded plan payload of 42,872 bytes. The canonical nonunit-affine fixture falls back; Keccak remains on its existing path. The matched three-word u64 ADD source's intended four-to-three case is additionally checked by root's separate large-anchor/paired worker before any performance conclusion. The scratch bound remains 65,536 bytes and primary output allocation is unchanged. Fewer generated values are **not** a removed full image-weight allocation: the previous row-stream baseline already used bounded scratch. Plan payload excludes allocator overhead/process RSS.

Canonical local artifacts: `/home/codex/work/evm-message-proof-artifacts/word-chiplets/column-groups-v1`. [runtime-manifest.json](runtime-manifest.json) binds all 92 actual libraries, exact frozen-6e features and asserted native-CPU/pclmulqdq flags. [validation.json](validation.json), [math.json](math.json) and [controls.json](controls.json) retain commands/hashes, scopes and telemetry. Proof bytes and binaries remain outside Git. Controls used four native/four Rayon workers, System allocation and a 24 GiB address-space cap. The verifier-only result is compilation, not a claim of portable full-proof execution.
