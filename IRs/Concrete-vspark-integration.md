# Matrix-graph backend integration

## Definition 1. Matrix graph

The matrix graph is the fixed verification key for the component library.
Its coefficients define the native equations, Boolean equations and left/right
message tuples. A node is a scalar or a sum of shifted, scaled child tensors;
shared children represent repeated matrix structure. This changes how the
backend stores and evaluates the fixed matrices, while retaining the EVM
component relations and their message protocols.

The integration imports the `vspark` branch at commit
`51606cde57657d6553ee01fd41806f19292a9dcd`.
[ProgramShape](../src/verifier/shape.rs) records component layouts and dimensions;
[Matrices](../src/verifier/matrices.rs) records and validates the graph.
[SparseProgram](../src/verifier/program.rs) is a construction input, consumed
when compiling the graph. Serialized keys contain the graph and shape, rather
than a second authoritative sparse tensor. The graph is bound into a new key
domain; proofs under the earlier key do not verify under the new key.

Verification evaluates the graph directly. Proving currently expands its
support once into a private cache. The ordinary `Verifier::new` and Boolean
verification APIs remain available. The symbolic execution-verifier extractor
evaluates the same graph over its scalar algebra.

## Definition 2. Distinguished component binding

Keccak and the native 256-bit integer product retain their existing interfaces.
Graph validation requires their exact canonical port matrices: a graph cannot
replace an operand, change its component ID or omit an operand while retaining
the distinguished component metadata. The product keeps its sixteen-word
native frame even when ordinary source words use Boolean coordinates.

Both native product reductions remain mandatory. Their security accounting is
in [the native-product note](Concrete-bitz-soundness.md). Active product visits
remain unsupported by symbolic verifier extraction. Aggregation retains its
conservative guard for libraries defining that relation.

DSL subcircuits describe aligned word/row blocks inside a component; they do
not introduce a runtime call. Duplicate-row removal is restricted to bodies
without authored subcircuit blocks, preserving their declared row intervals.

## Controlled whole-message comparison

One retained nested-success witness was proved cold and warm using the same
verifier within each backend. The old backend is commit
`6895c15af0f7586360859d79011917240b40f42b`. The graph arm uses this integration.
Each result below is one measurement, with tracing enabled in both arms.

| Quantity | Old backend | Matrix graph |
| --- | ---: | ---: |
| Validation, key setup and packing | 5.397 s | 20.931 s |
| Cold prove | 15.066 s | 23.052 s |
| Warm prove | 14.349 s | 14.288 s |
| Warm verify | 3.390 s | 0.240 s |
| Cold scatter/maps | 600.5 ms | 8,731.7 ms |
| Warm scatter/maps | 12.4 ms | 11.5 ms |
| Proof bytes | 115,521 | 114,753 |
| Process peak resident memory, both runs | 3,182,128 KiB | 2,991,216 KiB |

All four proofs verify. Cold/warm proof bytes are identical within each arm.
The graph makes verification about fourteen times faster in this comparison;
warm proving is effectively unchanged. Cold preparation and first proving
regress. Graph support expansion accounts for the additional cold scatter
time; key preparation is reported separately. Universal contraction remains
about 10.3 seconds in both arms. No prover-speedup claim follows from these
measurements.

The source and witness are fixed across arms: 922 source components plus
thirteen fixed boundary components, 428 source visits, seventeen Keccak
permutations, no native integer-product visits, 15,810 live packed words and
445 tiles. The source JSON SHA-256 is
`3340f0af861f154c250300acf79ea560394421dd5d67cc2578a62dee6022339a`.
This is the retained baseline source, before the complete program optimization
pass. Source compilation takes about 5.45 seconds separately. Timed proving
excludes a clone of the retained packed buffer and includes cold map expansion.

Both arms use protocol fourteen, the ordinary Boolean profile, inverse-rate
log one, a PCS stack log of sixteen, sixteen written lanes of 1,024 words,
24 backend threads and 48 Rayon threads. Header word bits fourteen describe
the layout rather than the PCS stack size. The host is an AMD EPYC 7443P;
the build uses ordinary release opt level three and generic x86_64 target
features, with no extra RUSTFLAGS. See [the message-proof reference](Concrete-message-proof.md)
for independent claim binding, rollback measurements and phase attribution.

## Remaining work

The current priority is the EVM program: word widths, component sharing and
splitting, visit distribution, message traffic and remaining precompiles.
The focused prover pass now removes
[inactive source-fold work](Prover-inactive-components.md) and redundant cold
sparse-support reconstruction. Broader scheduling changes remain follow-ups.
[OPT-004](Concrete-optimization-backlog.md#opt-004-input-only-witness-replay-and-transposed-production)
records input-only replay and direct transposed production as profiling
candidates. These measurements start from saved witness frames and therefore
do not measure execution-to-witness generation time.
