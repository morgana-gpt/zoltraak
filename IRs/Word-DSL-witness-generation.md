# Direct-word witness generation

The measured host-arithmetic change reduces complete connected witness
generation from 786.09 ms to 565.09 ms at 4,096 loop iterations: 28.1% less
time, or 1.39× faster. Every primary word, source trace, resource tuple and
admission result in the checked execution remains exact. Three complete
positive proof streams and three complete false-proof streams are
byte-identical between the two runtimes. This is a witness-generation result,
with no prover performance claim.

## Measured bottleneck

The unchanged reference executes 53,252 opcodes and retains 2,498,735 primary
words. Its actual chiplet/resource affine views contain 9,101,947 field
multiplications, including 8,356,404 unit coefficients. There are also
438,320 field-product admission checks. Source names have already been
resolved to column indices inside the compiler; the connected fixture still
constructs named input maps and checks its resource histories per visit.

The baseline evaluator uses the portable verifier field K for host affine
products, field instructions, zero-test inverses and field-product admission.
An isolated scan over the same actual affine operands takes 208.03 ms with K
and 39.23 ms with the existing native F64 implementation. A unit-coefficient
branch reduces the latter only to 37.43 ms, so that extra change was omitted.
The [baseline profile](../benchmarks/word-chiplets/witness-generation-baseline-profile.json)
retains the operand inventory and provenance.

## Implemented change

Prover builds [select the existing native F64 type](https://github.com/morgana-gpt/zoltraak/blob/840296f28ec29a0be9981d2c7e343354d0c16dac/src/dsl/word.rs#L9-L18)
for the same host field operations. A verifier-only consumer keeps portable
K. Both use GF(2⁶⁴) with the same polynomial basis. The
[multiplication/inverse helpers and affine evaluator](https://github.com/morgana-gpt/zoltraak/blob/840296f28ec29a0be9981d2c7e343354d0c16dac/src/dsl/word.rs#L365-L394)
change the arithmetic implementation. The
[field-product admission equality](https://github.com/morgana-gpt/zoltraak/blob/840296f28ec29a0be9981d2c7e343354d0c16dac/src/dsl/word.rs#L1410-L1418)
still runs for every visit. The generator's allocations, primary-word
retention, operation order and resource/call projections remain unchanged.

The production change touches one Rust source file. It introduces no new
dependency, protocol message, registry entry or source/schema change. The
release producer and the existing verifier-only consumer both compile.

## Exactness gate

The reference is published source
`ebb8aa61f044a6e788d0115992008e4eb34afa61`; the isolated candidate is compiled
from `992f8422890d554c88c41f53335f72b963cc5aec`, containing the production
change `840296f28ec29a0be9981d2c7e343354d0c16dac`. Both runtimes use the
accepted BE dependency graph and 92 hash-checked frozen libraries. The
global-block transport candidate is excluded from this comparison.

The [exact comparison driver](https://github.com/morgana-gpt/zoltraak/blob/992f8422890d554c88c41f53335f72b963cc5aec/benchmarks/word-chiplets/witness_generation_check.rs#L9-L23)
checks all execution fields. The completed gate establishes:

- All 350 existing source descriptions and compiled affine ports are equal.
- All 54,118 actual opcode visits across 1, 65 and 4,096 iterations have equal
  frames, source traces, outputs, resource tuples, returns and admission.
- 4,096 field-product/zero-test cases preserve products, inverse witnesses
  and admission, including the allowed free inverse when the tested value is zero.
- All 378 altered-input/arity decisions agree; 283 reject in both runtimes.
- Full fused proofs for the three workloads are byte-identical and verify
  with both runtimes.
- Fresh false proofs for a changed ADD result, JUMPI condition flag and public
  final accumulator are byte-identical and rejected by both runtimes.

The loop has no helper calls; its empty call records are compared exactly.
This gate does not claim transaction admission or authenticated Ethereum
state. The fixture retains its explicit initial/final resource snapshots.

## Paired generation measurement

The unchanged complete fixture runs in isolated processes with matching
salts and alternating process order. Each runtime has one warmup and four
measured 4,096-iteration samples. Both retain all source admission, reference
execution and resource-history checks. Native workers and RAYON_NUM_THREADS
are set to four; host generation itself remains sequential, with the System
allocator and the same 24 GiB address-space cap.

| Runtime | Median generation | Observed range |
| --- | ---: | ---: |
| Portable host field reference | 786.09 ms | 779.82–801.37 ms |
| Native host field candidate | 565.09 ms | 555.78–568.06 ms |

The separate diagnostic replays show source generation at 488.64 → 274.06 ms
and admission at 198.53 → 91.42 ms. These replays and the affine scans overlap;
they are not additive exclusive stages. Grouped replay also changes cache
and visit interleaving, so the remaining full-fixture time cannot be assigned
to maps or allocation solely by subtraction.

The [validation record](../benchmarks/word-chiplets/witness-generation-validation.json)
contains exact source/runtime identities, paired samples, positive/negative
proof hashes, command lines and artifact-manifest hashes. Frozen libraries
remain in `witness-generation-native-v1`; the complete gate and paired logs
remain in `witness-generation-gate-v1`. Build artifacts and proof binaries are
kept outside Git. No input-only retention or additional allocation/packing
optimization is part of this change.
