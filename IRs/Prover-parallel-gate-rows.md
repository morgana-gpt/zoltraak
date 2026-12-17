# Parallel construction of dense gate rows

The common quadratic prover constructs its existing dense ABC rows in parallel.
The source program, matrix graph, verifier, parameters and row coordinates are
unchanged. This candidate starts from the frozen dense backend at commit
`fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd`; it does not include the sparse
component-axis or delayed packed-Boolean candidates.

The original constructor enumerates component, gate-row and low-instance
indices in that order. The new constructor first stores those ordered triples
as jobs, then uses the existing indexed `parallel::map_collect`. Each job
allocates and fills exactly one owned ABC vector from the same channel slices
and instance stride as before. The result order is unchanged. There is no
second ABC payload or intermediate field copy.

For the retained ordinary EVM workload, the additional list has 80,382 jobs,
or 1,929,168 bytes of three `usize` indices on a 64-bit host. The payload still
has 293,541 ABC triples per workload copy. At 512 copies it is 7,214,063,616
bytes before allocation overhead. This candidate changes how that payload is
constructed; it does not reduce its size or alter the later instance passes.

A machine-local oracle extracts both actual constructor bodies and the actual
channel-value access implementation. It compares ordered row indices and every
ABC value on 320 cases: empty components, zero counts, irregular channel
widths, constant/bit/field columns, partial packed words, non-power-of-two
instance counts and low-instance strides up to 16. All 96,235 ordered rows and
4,129,868 triples agree with the serial constructor. The
[oracle evidence](data/prover-parallel-gate-rows-oracle.json) records source
hashes and reproduction paths.

The matched dense-backend measurement is complete: all twenty actual proofs
verify and all ten paired files match each other and the retained baseline.
The [full report](Prover-gate-rows-matched.md) preserves all samples, stage
tradeoffs, resource counters and provenance.
The delayed packed-Boolean path bypasses the ordinary dense constructor; an
improvement on the old dense path alone does not establish incremental value
on that newer representation.

## Stage and process-resource instrumentation

The separate profile candidate adds construction spans for native and Boolean
gate rows, and message/bind/regroup spans for the instance, component and row
axes. Local's common callback has its own span. These are inclusive nested
times; adding all span totals would double-count work.

The benchmark records per-proof `RUSAGE_SELF` deltas for user/system CPU time,
minor/major page faults, and voluntary/involuntary context switches. Sampling
surrounds the proving call; packed-buffer cloning and verification remain
outside it. CPU counters include every thread in the process. Failed sampling
or unsupported platforms emit null rather than fabricated zero counts.

This benchmark-only helper uses the 64-bit Linux `getrusage` ABI and introduces
no new dependency. A local C-header probe confirms its 144-byte structure and
the six used field offsets. An actual helper invocation records process
resource deltas, and a stage smoke run confirms both construction spans while
retaining equality with the serial rows. No timed proof is part of these
checks. The native benchmark executable is built with `target-cpu=native`
through the same tool manifest as the retained baseline.
