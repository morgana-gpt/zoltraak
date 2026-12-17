# EVM prover design and performance work

This pass concerns the prover's representations and execution. Opcode,
precompile and resource-program optimization remains shelved. The matrix key,
verifier equations and proof parameters remain fixed in each comparison.

## Current adopted runtime

The [final adoption report](Prover-final-adopted-runtime.md) binds source
`2a06296d689ffed7d0a67c21280786a73e9f8431` to the maintained CLI and frozen
native scaling executable. The cold CLI proving phase is 197.1 ms after setup,
with separate independent-claim verification and identical prior proof bytes.
Key preparation
is still a separate 20.13 s. Lazy maps prepare 120 of 998 components on first use.

At 512 / 1,024 / 1,536 / 2,048 copies, final-build medians are 0.751 / 1.346 /
2.064 / 2.712 s. All thirteen proofs verify, reject the changed public coordinate
and match the earlier integrated proofs exactly. The fixed matrix span stays
about 35–36 ms. This shows substantial-work scaling without the previous
dominant per-proof constant in this workload; it is not block throughput or a
universal scaling theorem. Peak cumulative process RSS is 7.55 GiB.

The startup adoption has mixed paired warm effects: one original 512-copy
cohort is +4.71%, while all five matched-gas medians improve in a separate
cohort. Both remain in the report. The sections below retain earlier
measurements with their own source/build scope.

## Components, instances and rows

A **component** is a fixed local constraint system and fixed port layout. Its
physical index is c. An **instance** is one witness frame for that component;
the public count n(c) specifies how many frames occur. A **row** is one local
quadratic equation. For row r and instance i, write its three evaluated linear
forms as A(c,i,r), B(c,i,r) and C(c,i,r). The equation is A·B + C = 0 in the
characteristic-two field. Native relations have their additional dedicated
protocols; this equation describes the ordinary local matrices.

The **ABC representation** stores those three evaluated values. Ordinary
Boolean rows start with Boolean values, while instance folding makes general
field values. The earlier dense construction expanded each initial bit into a
128-bit field element. At 512 workload copies it created 150,292,992 triples:
7.21 GB, or 6.72 GiB, before subsequent folds.

A **matrix key** describes the fixed coefficients of every local matrix and
port expression. The authoritative form is the recursive tensor graph. A
private normalized-support cache is derived from that same checked key or
its checked construction input; it has no separate public authority.

## Prover flow

1. Construct or load the fixed key and its derived caches. This is reusable
   setup, measured separately from proving.
2. Pack the component witnesses, including native relation checkpoints, and
   commit them. Typed public boundary adapters bind the admitted message.
3. Evaluate local rows and perform the instance, component and row reductions.
   Keccak's final base layer interleaves with the common reductions; an inclusive
   `Local` span therefore includes ordinary work as well as Keccak work.
4. Fold source witnesses and evaluate the required matrix polynomials at fresh
   off-cube challenges. Zero-count components have zero source contributions,
   but their matrix values can remain necessary after interpolation.
5. Open the committed witness at the resulting points through the PCS.

The [inactive-source identity](Prover-inactive-components.md) explains why
skipping zero-count source work is valid while dropping its matrix values
would be incorrect.

## Representation changes

| Representation | Current change or candidate | Required invariant |
| --- | --- | --- |
| Matrix arithmetic | [Equivalent native field evaluation](Concrete-prover-scalar.md), integrated | Same field basis and coefficient values; public graph evaluation and identity remain unchanged. |
| Component axis | [Sorted sparse sibling folds](Prover-sparse-component-axis.md), integrated | Retain original component indices and both equality weights, including an absent sibling's weight. |
| Static component maps | [Lazy preparation](https://github.com/morgana-gpt/zoltraak/blob/6c8fb6ec2c1207737275e40fee97bffbedb67d20/IRs/Prover-lazy-component-maps-runtime.md#L15-L110), integrated at `2a06296` | Same per-component channel rows, constants and ordered terms from the authoritative normalized support; only immutable coefficients cached. Later statements can activate previously unused components. |
| Support lookup | [Private cached component ranges](Concrete-prover-component-ranges.md), integrated | Exact original normalized slices and order; graph-derived fallback; no injected cache. |
| Large row construction | [Ordered parallel jobs](Prover-parallel-gate-rows.md), integrated in the dense fallback | Same row/instance ordering and values; no extra full ABC copy. The large ordinary Boolean path uses delayed expansion instead. |
| Ordinary Boolean instances | [Delayed field expansion](Prover-delayed-boolean-expansion.md), integrated | Exact coefficient messages and bound values; zero padding and original indices preserved; field/RMFE paths retain the general representation. |
| Initial Boolean message | [Six bit-plane projections](https://github.com/morgana-gpt/zoltraak/blob/3f4ad04bc21076919c0d81d26ad6e076bfe5aafd/IRs/Prover-boolean-first-message.md#L5-L37), integrated with the adjacent-product reduction | Exact four coefficients for arbitrary bits and unequal weight tails; keep the odd sibling’s weight, guards and later state. The [composed comparison](https://github.com/morgana-gpt/zoltraak/blob/a8ccc6a9b01bebf5c449f57e1fb4d0d98ccabbe7/IRs/Prover-boolean-fixed-xor-runtime.md#L23-L88) preserves 35 paired proofs across both panels. |
| Adjacent source products | [Explicit eight-lane XOR reduction](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/kernels/sumcheck.rs#L6-L68), integrated with the initial Boolean message | Exact original field dot products, tails and coefficients; native AVX2/VPCLMUL dispatch uses safe primitives and other targets retain the donor path. |
| Row scheduling | [Guarded weighted ranges](https://github.com/morgana-gpt/zoltraak/blob/cb447066397fbfc8bdd61a02e1218785b1c27c50/IRs/Prover-weighted-cutoff-measured.md#L1-L125), integrated at `1bb3017` | Preserve every row/index/arithmetic body and disjoint mutable slices. Domains of at most 256 instances retain the old schedule before scanning rows; source-field and first Boolean arithmetic are unchanged. |
| Boolean graph nodes | [Dependency-level evaluation](https://github.com/morgana-gpt/zoltraak/blob/0d84857ccf1c8c627f29011a49895315a8958ed6/IRs/Prover-boolean-matrix-levels.md#L1-L64), integrated API and EVM CLI configuration | Private graph-derived cache, fresh numerical values/factors, barrier before later levels, ordered roots. Generic verifier default remains selected roots; the EVM CLI explicitly selects parallel levels. All-root work can exceed a sparse selected closure. |
| Matrix row-point groups | [Measured independent group jobs](https://github.com/morgana-gpt/zoltraak/blob/82dc57450da9b7114bc303129e52162f6be3a442/IRs/Prover-parallel-matrix-groups.md#L27-L104), held after mixed whole-proof results | Keep all selected roots and exact scales, with private graph scratch and ordered result/error collection; no nested donor-pool dispatch. Local matrix work saves 15–25 ms, but the largest whole proof regresses. |
| Graph traversal | [Fixed topology experiment](https://github.com/morgana-gpt/zoltraak/blob/3f16f0c56b846ca5f7ad4828638fa37415d37289/IRs/Prover-fixed-root-topology.md#L64-L87), kept on its separate branch | Exact graph values and proof bytes, but mixed total timings; adoption is held. |

After d instance challenges, a folded Boolean value is a linear combination
of its original 2ᵈ bits: v = Σₘ χₘ(r₀,…,r₍d−1₎)·bₘ. At d = 3, one byte
identifies the original bits and a shared 256-entry field lookup table is
4 KiB. The delayed-expansion path uses that representation through three
binds, then materializes one eighth as many field triples. Activation depends
on public dimensions and predicted memory, with a dense fallback.

## Measurements and validation

The [controlled scaling study](Prover-scaling.md) retains cold/warm separation,
packing dimensions and every sample. The [combined runtime comparison](Concrete-combined-prover-runtime.md)
finds 340 → 239 ms for one copy after the first two representation changes,
with identical key and proof bytes. Large-case variance remains unresolved.
The subsequent delayed-expansion run reduces the 512-copy median from 6.00
to 1.43 seconds and process peak memory from 9.43 to 3.66 GiB. All ten proofs
match the baseline bytes. The one-copy dense fallback remains near 240 ms.

A further matched run with cached component ranges measures 235.5 → 215.5 ms
at one copy and 1.444 → 1.355 seconds at 512 copies. All ten proof pairs are
byte-identical. The isolated saving is approximately 18 ms from removing the
repeated full-support scan; differences in other spans are retained as
variation. The [complete range record](Concrete-prover-component-ranges.md#actual-matched-proof-measurements)
reports every sample and the one-time index-construction cost.

The separate [matched dense-construction comparison](Prover-gate-rows-matched.md)
measures 6.229 → 2.202 seconds at 512 copies after ordered parallel construction.
All ten proof pairs match the original baseline. Both arms use the older dense
backend, so this is not an incremental packed-path timing claim. The current
prover retains that constructor for its general dense fallback.

The [standalone Keccak component baseline](https://github.com/morgana-gpt/zoltraak/blob/1ff21f8d527e47b45462b55ab5f4e73e7ce5f1ff/IRs/Concrete-keccak-proving-baseline.md#L1-L45)
separates native work from the large EVM key and common reductions. Its paired
prefix reaches approximately 163,000 full calls/s at 6,144 calls on this host;
the complete proof includes public I/O and PCS and has different throughput.
Further Keccak tuning is not the current target.

Each candidate is checked against the existing dense/arithmetic oracle at
independent challenges, followed by complete proofs and exact baseline byte
comparisons. Proving remains untrusted: acceptance uses the unchanged key and
verifier. These performance comparisons do not establish a new semantic EVM
refinement theorem or transaction/block throughput claim.

The [current-library integration record](data/prover-current-library-integration.json)
additionally verifies the existing success and rollback claims against the
985-component source library and thirteen typed adapters. One and sixty-four
success-workload copies verify with the current key, including activation of
the packed path at sixty-four copies. These are functional integration checks,
not controlled timing measurements. After integrating cached ranges and
parallel dense-row construction, the success and rollback fixtures again
produce their exact previous proof bytes and verify against independent
claims under the same current key. The native CLI build and all-target Rust
check with BitZ also pass.

## Integrated core before lazy startup

Source `1bb30176777c0132a928adb5bb238407be60c51b` combines the first packed
Boolean message, fixed-XOR source products, guarded weighted row scheduling
and parallel Boolean matrix levels. The maintained EVM proof CLI selects the
parallel matrix evaluator; the generic verifier retains its selected-root
default and the proof relation/key/parameters are unchanged.

The [independently audited combined report](https://github.com/morgana-gpt/zoltraak/blob/be4e8b03ab637c5fa9d05473ab5e3059d94a106c/IRs/Prover-final-integrated-runtime.md#L17-L62) and
[summary](data/prover-final-integrated-summary.json) record 70
accepted proofs, rejection of every changed public coordinate and 35 identical
pairs. At 1 / 64 / 512 copies, fresh paired medians change 199.6 / 348.5 /
1,012.9 → 134.0 / 261.8 / 804.2 ms. In the separate matched-gas panel:

| Workload at about 7.55 million summed gas | Previous integrated path, seconds | Current combination, seconds |
| --- | ---: | ---: |
| Original | 0.912 | 0.747 |
| Eight-distinct SLOAD, 32-key trie | 1.517 | 0.989 |
| Eight-distinct SSTORE, 32-key trie | 1.344 | 0.853 |
| Eight-distinct SLOAD, 4,096-key trie | 2.750 | 1.761 |
| Eight-distinct SSTORE, 4,096-key trie | 2.348 | 1.468 |

These are closed reset-workload repetitions under one fixed key, not
transaction/block throughput. The [build record](data/prover-final-integrated-build.json)
identifies the actual frozen executables. Its algorithm files exactly match
the separately reviewed and measured candidates. Independent CLI verification
uses the literal typed claim and reproduces the old one-copy proof bytes.

In that pre-lazy CLI smoke, key preparation is a separate 20.25 s and the
first proof is 0.820 s, while the repeated proof table reports warm medians.
Its first call eagerly compiled static row maps for all components. The
adopted lazy preparation removes that all-component initialization; the
[final adopted report](Prover-final-adopted-runtime.md) measures the rebuilt CLI.
The structural Boolean level cache uses 14,600,176 bytes, built once per key.
Historical runtime/harness files are preserved; build-time source paths that
advance on main resolve through [pinned source snapshots](data/boolean-fixed-xor-integrated-main-source-snapshot.json).

## Authenticated storage controls

The [storage control study](../benchmarks/evm/storage-access/README.md) includes
twelve complete admitted-message fixtures: single, repeated and eight-distinct
SLOAD/SSTORE accesses in canonical 32-key and 4,096-key storage tries. All
thirty-seven proofs verify. The account trie has two fixed accounts; the
reported growth concerns storage authentication. Actual opened views and
hash blocks are counted independently of the full logical trie size.

The [matched-gas comparison](../benchmarks/storage-control/matched-gas/README.md)
then compares five workloads at about 7.55 million summed execution gas in
one native build under one key. The original takes 1.242 s; 32-key SLOAD and
SSTORE take 2.197 and 1.973 s; 4,096-key SLOAD and SSTORE take 4.049 and
3.455 s. All sixteen proofs verify. This uses the original benchmark's closed
repetition method, with reset state/run/allocator origins and distinct public
row addresses; it is not a transaction batch or one larger EVM message.

Small-proof milliseconds per gas therefore do not predict the bulk ordering.
The bulk common quadratic stage dominates, while matrix work stays near 0.1 s
and the paired Keccak prefix spans 36–63 ms. The exact per-component analysis
in that report identifies more long-vector concentration and bus work. It
rules out static-row fragmentation and simple padding as sufficient causes;
cache and scheduling effects remain hypotheses requiring measurement.

## Earlier substantial-work scaling before lazy startup

The [audited integrated scaling run](https://github.com/morgana-gpt/zoltraak/blob/5a1731f52ec5ef2aad57487736e9b25460174a69/IRs/Prover-final-large-scaling-measured.md#L1-L42)
measures 0.711 / 1.321 / 2.110 / 2.743 s at 512 / 1,024 / 1,536 / 2,048
copies: twice, three times and four times the useful workload take 1.857,
2.966 and 3.856 times the proving time. All thirteen proofs pass. The fixed
matrix span stays about 35 ms; cumulative RSS peaks at 7.99 GiB under a
24 GiB process ceiling. The report keeps complete ranges, PCS-domain steps,
setup/cold separation and reset-workload limits.

## Fixed-cost work and protocol boundary

The earlier path spent about 90 ms recovering required unvisited-component
matrices on each proof. Parallel dependency levels reduce this to about
35–36 ms on both original and storage controls. The full local-root plan
adds work for visited components; it does not drop any off-cube contribution.
Native/slot groups remain serial. The [node-level comparison](https://github.com/morgana-gpt/zoltraak/blob/0a14a1752cfd5759242c362e8455933e69051c96/IRs/Prover-boolean-matrix-levels-runtime.md#L23-L115)
retains the selected, serial-plan and parallel-plan controls, setup/cache cost
and verification-time differences.

The [three-group experiment](https://github.com/morgana-gpt/zoltraak/blob/82dc57450da9b7114bc303129e52162f6be3a442/IRs/Prover-parallel-matrix-groups.md#L27-L104)
and [full-root topology experiment](https://github.com/morgana-gpt/zoltraak/blob/3f16f0c56b846ca5f7ad4828638fa37415d37289/IRs/Prover-fixed-root-topology.md#L64-L87)
remain isolated after mixed whole-proof results. They are different from the
integrated node-level implementation.

Eager static row-map compilation was the final identified startup factor
(about 676 ms in the pre-lazy CLI smoke). Per-component preparation is now
integrated: the final CLI compiles 120 of 998 maps on first use, with a
58.4 ms scatter/map span and a 197.1 ms first proof. This prover cache is
separate from EVM storage-access warmth. The [paired startup report](https://github.com/morgana-gpt/zoltraak/blob/6c8fb6ec2c1207737275e40fee97bffbedb67d20/IRs/Prover-lazy-component-maps-runtime.md#L15-L110)
retains cold samples and mixed warm results, including one 512-copy +4.71%
median. No uniform warm speedup is claimed.

The [statement-active matrix review](Prover-statement-active-matrices-review.md)
describes a separate, unimplemented protocol proposal. Its Boolean mask is
derived from authenticated integer visit counts and then re-extended. It can
avoid inactive matrix reconstruction, but requires revised terminal claims,
recursive aggregation and version separation. The current generic accumulator
can still require a full-key evaluation. No masked protocol or changed proof
parameters are included in the measured runtime changes above.
