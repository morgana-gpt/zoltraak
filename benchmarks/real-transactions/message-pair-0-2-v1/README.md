# One accepted proof for two actual contract messages

The old single-tiling/Rs64 verifier accepts one proof containing the actual
transaction-0 and transaction-2 admitted messages. Both original witness frame
sets are preserved. The global allocator continues 1→295→553; its intermediate
value is matched internally, without a separate public allocator boundary or
reset. The fixed 910-component key and single entry are the same as the
original single-message proof key.

Transaction 1 and the state/accounting transition between the two message cuts
are omitted. This is a positive aggregate of two independently specified real
messages, not a contiguous execution prefix, full signed-transaction proof,
Osaka block validation or a full-block proof.

## Actual batching geometry

Source work is unchanged: 40,109 visits, 1,520,915 source words and 32,434,324
scalar Boolean row evaluations. The merged witness visits 195 definitions.

| Geometry | Separate-message sum | Merged |
| --- | ---: | ---: |
| Nominal processed row-packs | 778,731 | 620,911 |
| Retained row-pack capacity | 618,672 | 504,174 |
| Nonzero A/B/C packs | 614,698 | 500,957 |
| Retained padding lanes | 12,685,076 | 5,349,493 |

Merging removes 114,498 retained packs, **18.51%** of the separate capacity.
Merged retained padding is **16.58%**. Thirty visited definitions have at most
four visits; they account for **3.05%** of merged retained capacity. Thus the
many-low-count-definitions observation should be weighted by component size
and measured after merging message counts.

Retained rows are selected by observed A/B/C values. Their union can keep a
row for additional zero-valued live visits, so the merged live-slot capacity
need not equal the sum of separately retained live-slot capacities. Declared
scalar source work is identical; none of these capacity counts is a time model.
[Combined active CSV](combined-active-components.csv) and
[geometry summary](geometry-summary.json) include the exact counters/buckets.

## Complete proof gate

The accepted proof is 252,801 bytes. Changing the second public gas summary
makes it reject. There is one entry, no native receipt or pending native check,
and only the initial/final global allocator rows are public.

Four native/Rayon workers and a 24 GiB address-space cap were used. One
observed complete proof took 865.19 ms after packing; packing took 6.79 ms,
verification 181.55 ms and separate key construction 19,126.29 ms. This is one
correctness gate, not a warmed benchmark, speedup estimate or full-block
extrapolation. The attached process exited 0 and was reaped.

[Proof report](proof-report.json) and [manifest](manifest.json) record exact
source/input/output hashes, profile and execution limits. The large physical
frames/proof remain in the external HDD paths. Reproduce with
[message_pair_proof_run.py](../message_pair_proof_run.py), the pinned original
source, boundary phases and actual tx0-v15/tx2-v3 witnesses. No witness is
regathered or synthesized by this proof gate.
