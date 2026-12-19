# Full-block path and the load-balancing decision

The current performance baseline is **the original single tiling with Rs64**.
The complete 30-message historical pilot and its separate outer-accounting
gate now pass. Chiplets and secondary tiling are parked. The immediate task
is proof-only measurement on saved genuine witnesses: assess weighted padding
and component use, and compare 4 versus 24 workers. Witness generation stays
outside those timings; optimizing it is not part of this experiment.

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

The subsequent [paired thread control](../benchmarks/real-transactions/message-thread-control-v1/README.md)
uses those same saved witnesses at 4 and 24 workers. Its pack/prove medians
are **3.277 s** and **1.633 s**, respectively: **2.01×** speedup. The separate
traced inclusive IOP intervals are **2.205 s** and **1.149 s**. Both modes
produce the exact original proof bytes and identical utilization data. This
is a thread-scaling result on the historical pilot, not a larger-block result.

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

## Larger block selected for the next measurement

The next payload is actual Ethproofs block **26,235,159**: **532 transactions**,
**57,734,946 gas used** and a gas limit of **59,941,408**. It fills **96.32%**
of its gas limit, compared with the smaller historical pilot above. The public
input inventory contains 60 legacy, 463 type-2, six type-3 and three type-4
transactions, plus 16 withdrawals.

The downloaded inputs preserve every signed envelope. The input audit has
authenticated the supplied account/storage paths against the parent state
root, reproduced the canonical header hash, and matched transaction and
withdrawal commitments. This establishes the selected input data, rather than
its execution. Two witnessed accounts have unavailable initial code images;
all direct transaction targets have their required initial code. The original
files supply one ancestor header. A separate public acquisition now supplies
all 256 ancestor headers, with canonical hashes and parent links checked back
from the pinned target. A replay must still fail if it requests missing code
or an unavailable historical hash.
[Pinned input files, completed checks and remaining data limits](../benchmarks/real-transactions/ethproofs-public-inputs-v1/README.md).

The next implementation steps are:

1. Upgrade the native execution/advice stage inside witness generation to
   support the larger block. The current harness uses Revm to derive opcode
   traces, resource-access advice and state deltas from signed transactions,
   block context and authenticated state. A modern adapter must preserve the
   actual mainnet fork/blob schedules, system calls and withdrawals.
2. Connect actual message inputs to the RCS frontend, keeping unsupported
   paths explicit. Increasing the transaction count does not extend the old
   Shanghai specialization to Osaka, blobs or authorization transactions.
3. Generate one complete witness inventory, then measure that same inventory
   with the original single tiling and Rs64 at **4 and 24 workers**, serially.
   Report process CPU time, wall time, speedup and weighted component use.
   Keep witness generation and setup separate from the pack/prove interval.

Revm-derived advice is internal witness-generation data, not another trusted
external input. The RCS stage constructs component witnesses from it and
checks their relations; the outer consumer separately checks transaction
accounting and commitments. Revm currently does more than provide an optional
comparison, but using it is an implementation choice rather than a protocol
requirement. The reported pack/prove timings exclude all witness generation,
including this execution stage. These checks do not establish the still
unproved RCS/EVM semantic refinement theorem.

The [paired measurement runner](../benchmarks/real-transactions/message_aggregate_scaling.md)
is implemented as source, but has not been built or run. It retains the fixed
historical source/key checks. It therefore cannot substitute for the missing
execution/frontend work or authorize a new execution domain. There are no
larger-block execution, proof, utilization or throughput results yet.

The [original-RCS readiness audit](../benchmarks/real-transactions/ethproofs-public-inputs-v1/rcs-readiness.md)
locates the existing bodies and missing frontend paths. The historical key
explicitly excludes modern families; the larger block therefore needs a
separately reviewed source/key. A scoped admitted-message proof benchmark
can precede a complete outer block validator, but every actual component
witness must still close under its selected key.

## Further implementation work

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
