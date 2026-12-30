# Delayed ordinary Boolean expansion: reviewed prototype scope

Status: design only during the combined backend timing window. Root approved a separate d = 3 prototype after that window, subject to the source checks below. No program/compiler/security changes.

## Capture point

The ordinary Boolean branch in layer.rs takes Part.channels[3..6] with low = 0, before Common receives any instance challenge. tables::Map::compile classifies these channels as Boolean; Map::apply returns Values::Bits and clears the unused tail bits. The RMFE branch is separate and projects before creating its own dense rows. The prototype must capture Bits/missing rows directly and retain the dense fallback for any other Values variant. It must not construct gate_rows' full Vec<[F128;3]> merely to convert it.

Published baseline source (unchanged in the combined backend):
- fa9cb8ee331b2f234e8df3c3f40789b7c5ebc4fd, src/verifier/prover/tables.rs lines 103–108 and 161–171.
- Same commit, src/verifier/prover/layer.rs lines 14–33 and 469–483.

## Representation and exact invariant

Let r0,…,r(d−1) be exactly the challenges passed to the ordinary Boolean Cubic.bind during its instance axis. For each original Boolean row and each operand X ∈ {A,B,C}, its current entry j is

X_d(j) = Σ_m χ_m(r0,…,r(d−1)) · X_original(2^d j + m),

where 0 ≤ m < 2^d and missing original instances are zero. Thus a block of 2^d source bits is one integer mask. Define Φ_d(mask) as this same subset sum. One shared lookup table has 2^(2^d) F128 entries: 2, 4, 16, 256 at d = 0,1,2,3. At d = 3 it is 4 KiB. Build it by subset XOR of the 2^d equality weights, not by field multiplication for each mask. The possible d = 4 table would be 65,536 entries / 1 MiB; that is outside this initial prototype.

Keep original row/component indices and the original instance length. Missing channel rows and bits past that length are zero, even if a physical final word contains spare bits. A row with only one original live value still gains a factor (1 + r) whenever its missing sibling is bound; it is not a constant row. Do not renumber sparse component coordinates.

For message(), look up the current A/B/C values into the existing per-worker round scratch and invoke the unchanged local_round_part polynomial routine. This gives the exact same degree-three coefficient vector, including off-cube sibling terms. bind(r) appends r, rebuilds Φ, and folds public Weight.axes through the existing logic without materializing ABC. After the third bind, materialize only ceil(original_length / 8) triples per row and continue the existing dense/sparse-component logic. No transcript sample, schedule step, coefficient omission or challenge order changes. In particular, only actual Cubic.bind calls count: a Keccak pack callback that does not bind Common must not advance this state.

## Public activation and memory

Proposed conservative prototype activation: instance-axis width at least 3; initial predicted dense ABC payload at least 64 MiB; predicted net savings at transition at least 32 MiB. All estimates use authenticated counts, static row dimensions and representation kinds, never witness bit patterns. Include both the packed row metadata/bit planes and the smaller dense destination in the transition estimate. Exact constants remain reviewable; the existing dense path handles all smaller/unprofitable cases.

For the measured N = 512 workload, 150,292,992 initial triples occupy 7,214,063,616 bytes (6.719 GiB). At d = 3 their dense successor has 18,786,624 triples / 0.840 GiB, plus packed planes, descriptors and per-worker scratch. Packed bits themselves occupy about 54 MiB before row-allocation rounding. These are allocation predictions, not measured speed/RSS claims.

Keep field and RMFE Cubic construction dense. Preserve gate_rows as the dense fallback, allowing call_wrap's independent ordered-parallel constructor to remain a separate change. The new ordinary constructor selects the packed path before gate_rows is called.

## Required validation and measurement

Before any actual proof timing, compare exact message coefficients after each independently supplied challenge, materialized rows, final triples and all later component/row reductions with the old dense oracle. Cover short/odd lengths, empty/missing operands, nonzero spare tail bits, absent siblings, multiple weights, zero weights, sparse original component indices and mixed native/Boolean/RMFE paths. Verify public threshold selection and that no full ABC allocation occurs on the packed path. Then root runs actual same-key proof verification/byte parity and measures N = 1, 64, 512 with the unchanged profile/security parameters. No performance claim before those measurements.
