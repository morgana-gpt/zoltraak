# Pruned guarded source; focused gate stopped

The pruned source generation passed. It removed 134,249 unused new gates and
retained 35,075 new gates: 370 constants, 13,294 XOR and 21,411 AND gates. All
original gates and wire IDs stay fixed, as do original output positions and
all port/call expressions. The 303 guard outputs remain in the same positions.
All 670 records without guard outputs are canonical-byte-identical originals.
The complete per-source pruning/guard manifest is retained beside this file.

Pruned JSON SHA256:
`4d4e74b5cec637619254891e5859ab799300b9a2214a165d6dde1378c56dcb4e`.
Generator: [new-gate-only pruning](https://github.com/morgana-gpt/zoltraak/blob/31d3fa1c8c2ea7827997185138fedb2ee2b6e8ab/tools/evm-components/restricted_shanghai_overlay.py#L124-L161).
Input/worker hashes, commands, runtime/library checks and exits are recorded
in `summary.json` and `gate-provenance.json`. Generated 440 MB source stays
outside Git; the published generator and hash-pinned original reproduce it.

The focused driver compiled successfully against accepted core source
40975fb1eab0be883f924073c25b926482462bd1. It then stopped at original ID 206
on direct physical-port equality: the first differing affine term was
2112 → 2176. Additional guard register allocation shifts compiled transport
coordinates even though the original raw port expression is unchanged.
Session 76573 and all children exited and were reaped at that failure. The
native slot was released. The recorded seconds are source/acceptance-gate
durations, not a performance benchmark.

No full cost/tail/tag acceptance, local native fragment or outer secp check was
reached. No RCS Boolean-row overhead or native-message proof is claimed here.
The correction is source-only: [complete equation/port correspondence](https://github.com/morgana-gpt/zoltraak/blob/5fd9e9d8f62f40954eb0e96646a0c27f300f2257/benchmarks/real-transactions/ecrecover_wire_map.rs#L64-L134)
requires a forced, injective bit-offset-preserving word map for all original
Boolean rows and ports, with raw-prefix and exact Rust-tail checks. It rejects
unresolved ambiguity. Its additional paired-kernel tuple checks do not replace
that complete source mapping. The revised driver has not yet been compiled or
executed; it can reuse this pruned JSON in a separately coordinated gate.
