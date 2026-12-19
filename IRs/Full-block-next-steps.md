# Full-block path and the load-balancing decision

The current performance baseline is **the original single tiling with Rs64**.
The complete 30-message historical pilot and its separate outer-accounting
gate now pass. Secondary tiling work remains paused while broader real
workloads and execution coverage are assessed.

The base execution RCS targets Osaka. This pilot is Ethereum Shanghai block
18,884,864: 30 transactions, 4,266,500 charged gas and 16 withdrawals. It uses
the cached 897-definition execution library plus one appended ECRECOVER
worker, giving 898 source definitions and a 912-definition public bridge.
The [fork scope](Osaka-scope.md) separates this historical specialization
from general Osaka support.

## What now passes

All 30 real message witnesses close under one fixed source/key and continuous
allocator stream 1→6,434. They contain 674,321 component visits and 26,223,900
source witness words. The old single-tiling Rs64 aggregate proof is 336,321
bytes. It verifies, while altered public gas and native-output claims reject.
The three measured producer samples and separate traced diagnostic verify
and use identical proof bytes.
[Aggregate proof, metrics and component CSV](../benchmarks/real-transactions/message-aggregate-all30-v1/README.md).

The message proof establishes an admitted message's Pᵢ→Qᵢ transition. The
outer consumer recovers all 30 signed-envelope senders, computes nonce/gas
prepayment Pᵢ from the preceding settled root Sᵢ, compares that root with the
verified claim, and settles refunds and fees forward from Qᵢ to Sᵢ₊₁. No
reference state delta, phase root, receipt, status or gas observation supplies
authority to this accounting.

The separate outer gate now passes all 30 links. It verifies the exact proof,
checks both ECRECOVER receipts on the verifier's public bytes, binds 123 logs
and 30 outputs to public hashes, and matches complete receipt/bloom/gas
commitments. After the exact withdrawal commitment and credits, its final
state root matches the pinned header. The 123 historical-domain exclusions
are checked against the final verified aggregate counts. Signature recovery
and native recovery remain outside the measured RCS IOP.
[Actual outer gate and scope](../benchmarks/real-transactions/outer-all30-v1/README.md),
[fixed-key count domain](Original-EVM-fixed-key-historical-overlap.md).

## Measured baseline

Four workers, one fixed key and the same saved witnesses throughout:

| Measurement | Result |
| --- | ---: |
| Pack + prove, untraced median of three after one warmup | 3.177 s |
| Verify, measured separately and excluding key construction | 0.201 s |
| Diagnostic prover, excluding commitment and PCS | 2.090 s |
| Diagnostic commitment | 0.391 s |
| Diagnostic PCS opening | 0.585 s |

The three diagnostic values partition the separate 3.066 s traced prover
run. They must not be subtracted from the untraced median. Witness generation,
source compilation, witness validation, geometry scanning and key construction
are excluded from primary producer timings; setup remains recorded separately.
The five named IOP protocol roots alone total 1.954 s; the inclusive 2.090 s
figure also includes scatter/maps, OOD and unspanned work. These are
measurements of this pilot, not general Osaka or end-to-end gas/s guarantees.

The final bridge retains 8,853,107 Boolean row packs with 557,623,264 live
lanes and 8,975,584 padding lanes: **98.416% utilization**. The 31 components
visited at most four times account for **0.241%** of retained Boolean pack
capacity. The 123 components visited fewer than 64 times account for
**0.950%**. A count of rare definitions therefore overstates their share of
this block's retained Boolean work.

Padding occupies 1.584% of that Boolean capacity. This is a capacity
opportunity, not a proved timing bound: matrix, port, transpose, commitment
and native work have their own costs. Zero packs inside retained whole rows
also remain work. This one block supplies little evidence for prioritizing a
new tiling method over coverage and measured hot stages.

## Next implementation work

Keep the original backend while collecting additional real blocks with
different storage, call and opcode distributions. Measure the same weighted
retained packs, matrix/port terms and complete diagnostic budget before
reopening secondary tiling. The current results do not establish a worst-case
packing guarantee for every possible payload.

The historical wrapper supports the observed all-success type-0/1/2 domain
with bounded ECRECOVER. General Osaka still needs authorization/type-4 and
blob processing, complete floor settlement and required system transitions,
lifecycle coverage, and missing native handlers. The broader base target does
not make those connections complete. Exact parent/header/body authentication
also does not establish beacon consensus. Formal RCS/EVM semantic refinement
remains unproved and is separate from these actual runtime gates. Both
`full_block_accepted` and `fork_semantic_refinement_verified` remain false.

The [execution implementation map](Original-EVM-full-block-path.md),
[outer implementation](Original-EVM-outer-verifier-implementation.md) and
[fork audit](Osaka-scope.md#coverage-and-composition-still-required) locate
those boundaries. Earlier checkpoint reports remain historical evidence,
rather than the current whole-block coverage status.
