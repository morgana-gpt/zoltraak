# Profiling the common quadratic layer

Diagnostic only: add wall-clock span boundaries around the existing arithmetic, without changing the RCS, key, equations, transcript, profile or security parameters. The full current 998-component catalogue and original nested-success witness are retained. No pruning or prover optimization is included.

The original coarse 2,048-copy sample has a 1,814.930 ms common layer. Its non-overlapping named pieces are 9.232 ms Boolean capture, 97.275 ms product preparation, 14.948 ms first Boolean message, 273.752 ms materialization and 476.182 ms Keccak base with shared callbacks. Their difference from the parent is 943.542 ms. The 65.317 ms upper product tree is a child of product preparation and is not added again.

The new source spans split row/weight setup, product preparation, reductions before Keccak base, the base call, reductions after it and finalization. Each ordinary reduction round splits native/Boolean/bus message construction, transcript handling, their binds and axis transitions. The base call's nested ordinary reduction rounds are measured separately from its remaining Keccak-specific work and endpoint reduction. Coefficient construction includes scratch/weight preparation and the cubic arithmetic; it is not a pure field-multiplication microbenchmark.

The dedicated subscriber records inclusive and exclusive elapsed time per entered span path on each thread. It checks proper nesting and closed spans. Exclusive time subtracts immediate children; it does not sum concurrent worker CPU times. Shared callback costs are already inside the base parent. Materialization is already inside a Boolean bind; the first packed message is already inside Boolean messages. Every accounting table must retain these nesting relationships.

The driver is the unchanged larger-workload caller except for attaching the span-path report. It links native release dependencies. Run one cold one-copy invocation followed by three proofs at 2,048 copies, with 24 backend workers, 48 Rayon threads, a 24 GiB address-space ceiling and at least 32 GiB available host memory. Validation/packing/cloning and verification remain outside prove_ms. Verify every generated proof, reject the changed public tag and compare actual proof/header/statement bytes to the prior full-program artifacts. New tracing can perturb timings; use this as attribution, not as a before/after speedup comparison.

The [result and all three summaries](result.json), [non-overlapping breakdown](breakdown.csv), [representative span paths](span-paths.csv), [build manifest](build-manifest.json) and [execution manifest](root-manifest.json) retain the measured evidence. Binaries, generated circuit/witness data and proofs stay on HDD outside Git.

Build the explicit Cargo binary `evm-common-layer-profile` in `tools/evm-message-proof/Cargo.toml`, using native release flags. Record Cargo’s compiler-artifact output to identify its actual RCS rlib. The driver checks the new timer name after its first proof, before collecting large measurements. A preliminary manual-link attempt used a retained baseline rlib; it is preserved separately and excluded from the fine-grained results.

## Measured attribution

The correctly linked instrumented run produced four actual accepted proofs (one cold 1×, then three 2,048×), rejected the altered public tag each time, and preserved every earlier full-program proof byte. Typed statements and headers also match. All diagnostic timer names are present, all spans close, and the sum of exclusive descendant times matches the common parent to recorded timing precision. This is profiling, not a speedup comparison.

The representative sample is the one with median total proving time: 2,634.386 ms total and 1,778.173 ms common stage. Across the three large samples total proving is 2,602.297–2,853.664 ms and the common stage is 1,768.843–1,898.619 ms. Thus the figures below attribute a new comparable run, rather than pretending to recover exact subdivisions of the old 1,814.930 ms sample.

| Non-overlapping common-stage work | ms | Share of common stage |
| --- | ---: | ---: |
| Boolean sumcheck messages, including first packed message | 979.051 | 55.06% |
| Packed ABC conversion to field tables | 292.161 | 16.43% |
| Regrouping rows when switching axes | 204.542 | 11.50% |
| Remaining Boolean table folds | 155.128 | 8.72% |
| Resource-bus preparation, including upper product tree | 91.569 | 5.15% |
| Resource-bus messages and folds | 36.846 | 2.07% |
| Initial row/weight setup | 10.519 | 0.59% |
| Keccak base/endpoint work outside ordinary callbacks | 7.055 | 0.40% |
| Native/transcript/dispatch and other | 1.303 | 0.07% |

The first four ordinary reduction rounds, before entering the Keccak base, take 1,244.214 ms. Within them Boolean message construction takes 852.636 ms, including 15.727 ms for the first packed message. Excluding the nested first packed message leaves 836.909 ms in message construction and its wrappers, predominantly the other three messages. Boolean binds take 362.846 ms, including 292.161 ms conversion of the packed ABC tables; the remaining binds take 70.685 ms. Bus messages/binds add 28.109 ms, and native/transcript/dispatch work is small. This identifies the bulk of the formerly unnamed ~944 ms: ordinary sumcheck work before the base call, especially message construction.

The Keccak-base parent is 431.793 ms in this sample: **424.738 ms of ordinary shared callbacks**, plus **7.055 ms outside those callbacks**, covering Keccak-base and endpoint work. Inside the shared callbacks are 126.414 ms Boolean messages, 84.442 ms Boolean binds and 204.541 ms axis transitions, plus small bus/native/transcript costs. Axis transitions regroup the reduced tables for their next coordinate, including sorting/moving entries and allocation/release of row buffers; the timer does not isolate allocation alone. After-base rounds take only 0.049 ms. The other eleven paired Keccak layers, outside the common-stage table, take 68.791 ms.

Consequently the old 476 ms label is neither pure Keccak time nor the whole nonlinear-reduction stage. Ordinary local-check sumcheck work is scheduled before, during and after that call. The Boolean message timer includes preparing per-worker scratch and equality weights as well as cubic coefficient arithmetic; it is not a count of field multiplications alone. Resource-bus preparation includes its upper product tree. Materialization is inside Boolean binds, and the first packed message is inside Boolean messages; the table separates these without double-counting.

No numeric/protocol change is adopted into production. Instrumentation and records remain on the diagnostic branch. The excluded preliminary manual-link attempt is documented above and contributes none of these fine-grained measurements.
