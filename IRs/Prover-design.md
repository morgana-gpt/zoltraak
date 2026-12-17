# EVM prover design and performance work

The active work concerns the prover's representations and execution. Opcode,
precompile and resource-program optimization is shelved. The matrix key,
verifier equations and proof parameters remain fixed in each comparison.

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
field values. The current dense construction expands each initial bit into a
128-bit field element. At 512 workload copies it creates 150,292,992 triples:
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
| Support lookup | [Private cached component ranges](Concrete-prover-component-ranges.md), integrated | Exact original normalized slices and order; graph-derived fallback; no injected cache. |
| Large row construction | [Ordered parallel jobs](Prover-parallel-gate-rows.md), integrated in the dense fallback | Same row/instance ordering and values; no extra full ABC copy. The large ordinary Boolean path uses delayed expansion instead. |
| Ordinary Boolean instances | [Delayed field expansion](Prover-delayed-boolean-expansion.md), integrated | Exact coefficient messages and bound values; zero padding and original indices preserved; field/RMFE paths retain the general representation. |
| Initial Boolean message | [Six bit-plane projections](https://github.com/morgana-gpt/zoltraak/blob/3f4ad04bc21076919c0d81d26ad6e076bfe5aafd/IRs/Prover-boolean-first-message.md#L5-L37), integrated with the adjacent-product reduction | Exact four coefficients for arbitrary bits and unequal weight tails; keep the odd sibling’s weight, guards and later state. The [composed comparison](https://github.com/morgana-gpt/zoltraak/blob/a8ccc6a9b01bebf5c449f57e1fb4d0d98ccabbe7/IRs/Prover-boolean-fixed-xor-runtime.md#L23-L88) preserves 35 paired proofs across both panels. |
| Adjacent source products | [Explicit eight-lane XOR reduction](https://github.com/morgana-gpt/zoltraak/blob/0875ad40dcae83a942dd0697ea0762fed63a175c/src/kernels/sumcheck.rs#L6-L68), integrated with the initial Boolean message | Exact original field dot products, tails and coefficients; native AVX2/VPCLMUL dispatch uses safe primitives and other targets retain the donor path. |
| Row scheduling | [Measured weighted ranges](https://github.com/morgana-gpt/zoltraak/blob/554f23bc1630744b89f5c2fb071419eda192413b/IRs/Prover-weighted-row-scheduler-measured.md#L1-L127), separate candidate awaiting incremental comparison | Preserve every row, index and arithmetic body; partition mutable rows into disjoint ordered slices; retain small-vector scheduling. The standalone comparison improves storage proof medians 38–42%; combination gains are not assumed. |
| Matrix row-point groups | [Measured independent group jobs](https://github.com/morgana-gpt/zoltraak/blob/82dc57450da9b7114bc303129e52162f6be3a442/IRs/Prover-parallel-matrix-groups.md#L27-L104), held after mixed whole-proof results | Keep all selected roots and exact scales, with private graph scratch and ordered result/error collection; no nested donor-pool dispatch. Local matrix work saves 15–25 ms, but the largest whole proof regresses. |
| Graph traversal | [Fixed topology experiment](https://github.com/morgana-gpt/zoltraak/blob/3f16f0c56b846ca5f7ad4828638fa37415d37289/IRs/Prover-fixed-root-topology.md#L64-L87), kept on its separate branch | Exact graph values and proof bytes, but mixed total timings; adoption is held. |

After d instance challenges, a folded Boolean value is a linear combination
of its original 2ᵈ bits: v = Σₘ χₘ(r₀,…,r₍d−1₎)·bₘ. At d = 3, one byte
identifies the original bits and a shared 256-entry field lookup table is
4 KiB. The delayed-expansion prototype uses that representation through three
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

## Integrated initial Boolean message and source reduction

The latest [two-panel matched comparison](https://github.com/morgana-gpt/zoltraak/blob/a8ccc6a9b01bebf5c449f57e1fb4d0d98ccabbe7/IRs/Prover-boolean-fixed-xor-runtime.md#L23-L116)
verifies 70 proofs and preserves all 35 pairs. At 1 / 64 / 512 copies,
medians change 204.6 / 381.1 / 1,367.4 → 199.1 / 348.2 / 992.0 ms.
In the separate matched-gas panel, original / 32-key SLOAD / 32-key SSTORE /
4,096-key SLOAD / 4,096-key SSTORE change 1.235 / 2.223 / 1.949 / 4.070 /
3.501 → 0.884 / 1.545 / 1.320 / 2.781 / 2.375 s. These are repeated closed
workloads under one key, not transaction/block throughput. The report retains
all ranges, setup costs, source/build differences and phase controls.

The integrated source is byte-identical in both changed files to the measured
composition. Main's native tool build and all-target check pass; its fresh
[build manifest](data/boolean-fixed-xor-integrated-main-build.json) freezes
separate binaries for the next incremental comparison. Historical frozen
builds are preserved. Weighted row scheduling and matrix group concurrency
remain separately measured candidates.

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

## Remaining fixed-cost target

The actual universal-reduction profile still spends about 90 ms evaluating
inactive components' matrices: roughly 21 ms discovering graph reachability
and 61 ms evaluating the reachable nodes. These matrix values remain required
by the current off-cube component product. A private immutable topology cache
was tested on the current 998-component key: all nineteen paired proofs match,
but timing changes are mixed (207 → 193 ms at one copy; 1.288 → 1.344 seconds
at 512 copies). It remains isolated. The full comparison is linked above.

The experiment removes repeated discovery but exposes a compiler regression
in an unchanged adjacent-product kernel: iterator reductions become calls
inside its vector loop. Its source-fold span rises from about 10.5 to 16.2 ms.
The follow-up [fixed-size XOR reduction measurement](https://github.com/morgana-gpt/zoltraak/blob/6b4ba0db5adc95582286f712178cd595af1e0621/IRs/Prover-adjacent-dot-fixed-xor.md#L28-L51)
preserves all nineteen paired proofs and saves about 2 ms in source folds.
Whole-proof results remain mixed: 1.296 → 1.360 seconds at 512 copies. Nine
inspected cubic hot functions have identical normalized instructions, which
does not establish the cause of that common-stage difference. Those standalone
results did not justify adoption. The subsequent [combined Boolean/source-fold
comparison](https://github.com/morgana-gpt/zoltraak/blob/a8ccc6a9b01bebf5c449f57e1fb4d0d98ccabbe7/IRs/Prover-boolean-fixed-xor-runtime.md#L23-L88)
improves every measured median and preserves 35 proof pairs; those two source
changes are integrated at `0875ad40dcae83a942dd0697ea0762fed63a175c`.
The topology cache remains isolated.

The [statement-active matrix review](Prover-statement-active-matrices-review.md)
describes a separate, unimplemented protocol proposal. Its Boolean mask is
derived from authenticated integer visit counts and then re-extended. It can
avoid inactive matrix reconstruction, but requires revised terminal claims,
recursive aggregation and version separation. The current generic accumulator
can still require a full-key evaluation. No masked protocol or changed proof
parameters are included in the measured runtime changes above.
