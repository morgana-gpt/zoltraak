# Profiling the common quadratic layer

Diagnostic only: add wall-clock span boundaries around the existing arithmetic, without changing the RCS, key, equations, transcript, profile or security parameters. The full current 998-component catalogue and original nested-success witness are retained. No pruning or prover optimization is included.

The original coarse 2,048-copy sample has a 1,814.930 ms common layer. Its non-overlapping named pieces are 9.232 ms Boolean capture, 97.275 ms product preparation, 14.948 ms first Boolean message, 273.752 ms materialization and 476.182 ms Keccak base with shared callbacks. Their difference from the parent is 943.542 ms. The 65.317 ms upper product tree is a child of product preparation and is not added again.

The new source spans split row/weight setup, product preparation, reductions before Keccak base, the base call, reductions after it and finalization. Each ordinary reduction round splits native/Boolean/bus message construction, transcript handling, their binds and axis transitions. The base call's nested ordinary reduction rounds are measured separately from its remaining Keccak-specific work and endpoint reduction. Coefficient construction includes scratch/weight preparation and the cubic arithmetic; it is not a pure field-multiplication microbenchmark.

The dedicated subscriber records inclusive and exclusive elapsed time per entered span path on each thread. It checks proper nesting and closed spans. Exclusive time subtracts immediate children; it does not sum concurrent worker CPU times. Shared callback costs are already inside the base parent. Materialization is already inside a Boolean bind; the first packed message is already inside Boolean messages. Every accounting table must retain these nesting relationships.

The driver is the unchanged larger-workload caller except for attaching the span-path report. It links native release dependencies. Run one cold one-copy invocation followed by three proofs at 2,048 copies, with 24 backend workers, 48 Rayon threads, a 24 GiB address-space ceiling and at least 32 GiB available host memory. Validation/packing/cloning and verification remain outside prove_ms. Verify every generated proof, reject the changed public tag and compare actual proof/header/statement bytes to the prior full-program artifacts. New tracing can perturb timings; use this as attribution, not as a before/after speedup comparison.

Actual results and hashes will be attached after the measured run. Binaries, generated circuit/witness data and proofs stay on HDD outside Git.
