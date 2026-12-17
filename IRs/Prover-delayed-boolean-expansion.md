# Delaying ordinary Boolean ABC expansion

This prover-only candidate retains the original packed A/B/C columns for the
first three instance folds. It avoids constructing the full initial tensor of
F128 triples. The source program, compiler, key, verifier, profile, protocol and
security parameters are unchanged. It starts from the jointly verified
combined backend at `60d0e473d0f085d80609c4c65236e1531f6aa7dc`.

## Capture and activation

Channels 3–5 are produced as packed Boolean `Values::Bits`, with the final
partial word masked. The ordinary Boolean constructor captures them before
any instance projection. Missing operand rows mean zero. Any other `Values`
variant retains dense construction; native-field and RMFE construction remain
dense through their existing paths.

Activation uses public counts and row dimensions: at least three instance-axis
bits, predicted initial dense ABC payload at least 64 MiB, and predicted net
saving at transition at least 32 MiB. The estimate includes packed planes and
row descriptors alongside the smaller dense destination. It never inspects
witness bit patterns. Smaller executions exit after the public size estimate,
without scanning channel representations. The recorded one- through four-copy
workloads therefore retain the existing dense path.

The capture path copies packed planes directly. It does not call `gate_rows`
to construct a full dense tensor and then convert it. The original `gate_rows`
function remains the fallback, allowing its independent ordered-parallel
constructor optimization to stay separate.

## Exact folded representation

After d actual instance challenges r₀,…,r(d−1), a current operand entry j is

X_d(j) = Σ_m χ_m(r₀,…,r(d−1)) · X_original(2^d·j + m),

where 0 ≤ m < 2^d, X is A, B or C, and missing original instances are zero.
A block of 2^d source bits is one mask. A shared codebook maps each mask to
that same subset sum of equality weights. The codebook has 2, 4, 16 and 256
F128 entries at d = 0, 1, 2 and 3; its largest size is 4 KiB. It is built by
subset XOR, with no field multiplication per mask.

Each early message streams codebook results into the existing per-worker
scratch and calls the unchanged cubic coefficient routine. Each bind records
only the actual ordinary Boolean challenge and folds the existing weight
axes. No transcript sample, schedule step or polynomial coefficient changes.
Special Keccak callbacks that do not bind the common layer do not advance the
codebook. Original row/component coordinates are preserved.

After the third bind, only ceil(original instance count / 8) triples per row
are materialized. The existing dense folding and sparse component-axis
reduction then continue. A short row still acquires the correct zero-sibling
factors at every fold; it is not treated as a constant. Physical spare bits
past its original length are ignored.

For the recorded 512-copy workload, the initial 150,292,992 triples would
occupy 6.719 GiB. Their successor after three folds occupies 0.840 GiB, plus
packed planes, descriptors and worker scratch. These are payload/allocation
predictions, not measured peak RSS or speed claims.

## Validation status

The native release build passes. Focused dense-oracle checks compare every
coefficient after independent challenges, the exact materialized rows after
three binds, and terminal values after all instance/component/row reductions.
They cover short/odd rows, empty rows, missing operands, dirty spare tail bits,
zero/one and extension-field challenges, multiple/zero weights, and sparse
original component indices. Short instance axes materialize correctly on
transition. A qualifying capture is checked before the 96 MiB dense tensor
would be allocated, and an already-projected field variant is rejected.
The existing Boolean matrix-validation regression also passes.

The [build and oracle record](data/delayed-boolean-build.json) includes exact
native settings, executable/library hashes and the unchanged extended-harness
source hash. Actual proof verification, byte parity, proving time and peak RSS
remain pending. Those measurements must precede an integration assessment.
