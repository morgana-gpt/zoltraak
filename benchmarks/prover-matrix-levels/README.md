# Matrix dependency levels in the current EVM key

This read-only analysis measures graph structure for planning the remaining fixed matrix evaluation. It runs no proof and changes no program or protocol. The source library has 985 components; typed adapters produce the same 998-component key as the proving studies. The original one-copy statement has 120 visited components.

A node's dependency level is zero if it has no children, otherwise one plus the maximum child level. Every child belongs to an earlier level. Nodes within one level can therefore read completed earlier levels independently. The current native compilation only recognizes splits and removes duplicate same-child alias references; it preserves the authored dependency closure and levels. Authored patch-edge counts in the report are not native instruction counts.

| Matrix group | Selected roots | Reachable nodes | Nonempty levels | Maximum node patches | Unique authored suffixes |
| --- | --- | ---: | ---: | ---: | ---: |
| Native ABC | All | 0 | 0 | 0 | 0 |
| Boolean ABC | All | 646,960 | 29 | 2 | 716 |
| Slot/port | All | 169,023 | 22 | 2 | 535 |
| Native ABC | Unvisited components | 0 | 0 | 0 | 0 |
| Boolean ABC | Unvisited components | 581,275 | 29 | 2 | 694 |
| Slot/port | Unvisited components | 155,605 | 22 | 2 | 450 |

The full Boolean graph's widest levels contain 57,093 and 57,075 nodes. Only its scalar level has fewer than 96 nodes. The full slot graph's widest level contains 11,476 nodes; every nonempty level has at least 96 nodes. The global description contains 815,983 nodes. Group closures overlap and their numeric values cannot generally be shared across different row points.

The empty native-ABC group does not remove cryptographic work: each original workload copy still makes 17 native Keccak calls and their port matrices are in the slot group. “Unvisited” here refers to the retained original statement, while “All” includes every component and is the candidate fixed cache closure. No inactive matrix is skipped from the existing proof relation.

These widths/depths describe this key, not every valid tensor graph. Same-shape alias/sum chains can have arbitrary depth. Geometry alone supplies no speedup claim. A proposed evaluator must preserve all field coefficients, per-point factors, root/dimension validation and a barrier before later levels read values. Full-root caching adds work for visited components; the earlier topology study's overhead remains relevant.

The [analysis source](analyze.rs), [complete level histogram](report.json), [input hashes](manifest.json) and [link command](link.json) preserve the extraction. The source reads the circuit-library JSON, original statement JSON and output filename as its three arguments. Its only inputs besides those files are the unchanged linked native prover library and default key profile. Key compilation/preparation took 25.594 seconds in this analysis; that setup number is not a proving benchmark. The binary stays on HDD.
