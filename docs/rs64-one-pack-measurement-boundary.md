# Rs64 one-pack measurement boundary

Source-only audit, 18 December 2026. No native run, implementation or timing result. The pilot is owned by the EVM agent; direct-PCS and signing implementations remain parked. Citations pin the actual published native quadratic benchmark source 74f7da4fa67f2c29d69c0b5fbdc71f8851c16675. Exact runtime linkage/native flags remain the pilot runner's responsibility.

## What counts as one pack

A production Rs64 pack is one Boolean R1CS constraint row evaluated at up to 64 instances, stored as three ABC u64 operands. It is not one whole 64-bit arithmetic invocation: a 64-bit AND has 64 Boolean rows and therefore 64 row-packs when visited once. See [the production Operands representation](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/rs64.rs#L124-L150).

For C components, R rows per component and N actual visits each, report:

- Nominal allocated row-packs: C·R·ceil(N/64), with 24 bytes of ABC payload per pack.
- Actually retained row-packs after zero-row elision, separately.
- Actual live Boolean cells: C·R·N, versus nominal capacity 64·C·R·ceil(N/64).
- Source words, actual constraint rows, public padded row/component cube widths, and complete proof/PCS geometry separately.

At N = 1 and N = 64, both cases allocate C·R row-packs, but they contain C·R and 64C·R actual cells respectively. Do not divide both by 64N or label a 64-row bundle a single primitive pack. Row counts 64/1024/4096 give row cube widths 6/10/12; component counts 1/8/64 add component widths 0/3/6, subject to the actual entry component/program shape.

## The existing Prepared API really admits N = 1 and N = 64

[Prepared::new](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/axis_bench/quadratic.rs#L39-L108) rejects empty frames and malformed dimensions, not counts below 256. It transposes exactly the supplied live frames into zero-filled 64-lane tiles and allocates ceil(N/64) u64 values per ABC row. Its instance width is max(ceil_log2(N), 6); both 1 and 64 therefore have six low instance bits and no high-instance sumcheck rounds.

Thus N = 64 is a genuine single pack PER ROW. N = 1 is an actual one-live-instance shape with 63 zero lanes per row. No N = 256 substitute is needed. A one-row Layer produces exactly one primitive pack; normal AND bundles produce the row-packs counted above.

Prepared uses independent source-bit transpose and affine evaluation around the production message/fold/Cubic/normalization kernels. Its [affine evaluator](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/axis_bench.rs#L58-L76) initializes a true constant as all ones then masks the final partial pack. The actual [production Boolean map](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/tables.rs#L140-L171) has the same live-prefix rule. Production primary packing has separate short/full transpose paths and [raises instance_bits to the backend minimum](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/pack.rs#L270-L305).

## All-zero ABC is a real fast path, not a worst-case retained pack

Both [Prepared::prove](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/axis_bench/quadratic.rs#L119-L150) and [production packed_rs64](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L248-L302) discard a row if every packed value of all three operands is zero. All-zero witness frames for homogeneous AND therefore yield zero retained rows; they do not execute the retained-pack message/fold inner loops. The proof is not empty: fixed RS64 transcript output, query/grind, row/component rounds, normalization and terminal claims still exist.

Three distinct controls prevent misleading interpretation:

1. Zero ABC: ordinary homogeneous AND with zero frames. Label it the production zero-elision path. Prepared cannot force a zero row to remain. A forced-zero kernel measurement would need a direct-source wrapper passing zero Operands directly to the unchanged production message/fold kernels; label that separate from actual common-layer selection.
2. One nonzero instance and 63 zero instances, with EVERY desired Boolean row retained. For a bundle of independent AND words, use a = b = c = u64::MAX in each word triple of the one live frame, and zero all other frames. Each selected row then has ABC words (1,1,1). Using witness words (1,1,1) instead keeps only one row of every 64-row word bundle.
3. Valid zero witness with affine constants: e.g. A = 1, B = x, C = x at x = 0. This is a valid zero input but nonzero ABC: at N = 1 the constant A pack is 1, whereas at N = 64 it is u64::MAX. Such rows are retained and normalization sees the actual constant. Do not emulate inactive lanes as constant-one lanes.

For homogeneous maps, N = 1 on the all-ones live frame and N = 64 with only frame 0 nonzero give identical packed ABC and retained-row counts. Preparation loop lengths and transcript header/challenges differ. This is a useful exact control for padding semantics, not a promise of equal timings.

Zero local residual at the Boolean interpolation points also does not make the off-domain polynomial zero: a genuine nonzero pack still runs the RS interpolation/product checks. Conversely, zero values do trigger several source optimizations: packed_rs64's row filter; zero-scale checks in [message](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/rs64.rs#L241-L278); and zero-word/scale skips in [normalization](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/rs64.rs#L460-L499).

## Shared work is not a per-component charge

Production packed_rs64 collects kept rows from ALL components into one message/fold call and one Cubic with component coordinates. It sends one 64-value RS message, draws one zeta and builds one fold lookup table. Component/row indices remain in the public weighted sparse cube; there is no complete standalone local proof per component.

The [global common layer](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L591-L635) samples both native and Boolean queries and incorporates the bus. Its [active rounds share transcript challenges](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L471-L505), and [six low normalization rounds also share native/bus work](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L673-L705). Different component counts add logarithmic component rounds and sparse data work, not C complete transcripts.

Static Rs64 extension tables use a [process-wide OnceLock](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/rs64.rs#L25-L34); warm this once and report any first-use separately. The challenge-dependent 2048-entry [fold lookup is rebuilt once per common-layer call](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/rs64.rs#L319-L339), even with no retained rows. Normalization's per-worker buckets and lookup/reduction overhead are also shared. Do not charge any of these once per row-pack or once per source component by multiplying a standalone timing.

The conditional Prepared proof has only one component and one Boolean query; it excludes native checks, bus, commitment and PCS, and authenticates the original-ABC endpoint against known arrays rather than a commitment. Its [module contract](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/axis_bench/quadratic.rs#L1-L11) is explicit. It is suitable for exact one-pack kernel/conditional-reduction data, but its complete time is not a per-component production proof cost.

## Reporting and extrapolation boundary

For the C = 1/8/64 pilot and count 1/64, retain actual nonempty source frames, the genuine entry receipt and production Rs64 profile. Inspect the actual header rather than inferring component dimensions from C (the entry may add a component or change the cube). Report source packing, scatter/affine maps, RS message, fold, common Boolean responses/binds, normalization, entire common layer and complete proof separately. Independent medians must not be added.

The full production proof has [one commitment/OOD, common layer, universal contraction, primary tiling and PCS](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/mod.rs#L60-L117). Count 64 has 64 times as many live source frames as count 1 and may have a larger PCS domain, even though the Boolean row-pack count is identical. Do not label that full difference a padding cost. Zero-visit components are another case: production [does not allocate their input/channels](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/tables.rs#L413-L445); they cannot stand in for cold components visited once.

A useful per-pack diagnostic is message/fold/normalization worker cost divided by the declared or retained row-pack count, naming which denominator is used and keeping fixed setup separately. It is not a universal marginal cost: pool grain, affine sparsity, zero patterns, row/component folds and transcript sharing change scaling. Require actual verification and emitted false-result controls; an all-zero positive alone is insufficient. No estimate for all catalogue components follows until their row counts, constant patterns, local engines and shared proof geometry are accounted for.

## Heterogeneous cold-once geometry audit

This section applies specifically to every active component having one visit under Rs64 (six low instance bits, no high instance rounds). Let S be the sum of retained Boolean rows, and Z = 2^z the public component cube. Each retained row starts with one folded ABC triple: [packed_rs64 indexes it by row/component and uses widths (0,z,a,0)](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L255-L300). The existing Cubic and layer source files have identical hashes in integration 0a502cf0672400075c34d616e792ba3b47ac541c and the cited native source; this is a source check, not a new execution.

The component transition does NOT unconditionally allocate a Z × 2^a rectangle. [component_axis](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/cubic.rs#L436-L483) first groups entries by Boolean row and sorts their component indices. It computes H = number of nonzero triples and D = sum over groups of (highest present component index + 1). Its dense branch is admitted only if D ≤ 2H, hence the dense vectors contain at most 2S logical ABC slots. Otherwise it keeps only indexed nonzero triples. Map/vector metadata, capacities and coexistence during collection add overhead, but remain proportional to actual support rather than an unconditional component-by-maximum-row rectangle.

[Sparse component responses](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/cubic.rs#L296-L341) create two temporary entries only for a parent pair with at least one present child; they preserve the absent sibling's equality weight for the off-cube polynomial. [Sparse binding](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/cubic.rs#L350-L394) merges those children in place and removes zero triples. It does not fill missing component addresses.

Once all component bits collapse, [next()](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/cubic.rs#L396-L434) converts each surviving row group to one triple, then materializes the row-axis prefix through the highest surviving row index. For this Boolean cold-once shape there is ONE such prefix, bounded by 2^a, not one per component. Row messages/folds subsequently shrink that prefix. No step in this path introduces the forbidden Z × 2^a payload.

There are two qualifications to a simple sum-of-rows timing estimate:

- Component-round WORK need not be a single linear pass in S. A row belonging to one or a few components may keep an entry through all z challenges before its component coordinate collapses. Component message/bind work can therefore scale as O(S·z), plus group sorting/metadata, although many shared rows coalesce geometrically. Even a short dense prefix must retain the missing high-component selectors through later rounds. Uniform-row C = 1/8/64 pilot populations do not determine the coefficient for a heterogeneous long tail.
- Dense equality vectors do exist, separately: [packed_rs64 builds component and row equality tables](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L275-L300) of Z and 2^a entries. These are not their product, but a is the actual global program output width, not the sum of Boolean row counts. [Normalization](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L675-L691) rebuilds these weights and enumerates all original channel row prefixes, even rows elided from the message/fold path; zero words are skipped inside its kernel.

The parent-provided 397-source subtotal of 726,544 Boolean rows therefore bounds nominal one-visit Boolean row-packs, not a measured complete-catalogue time. It does not count the 18 Keccak adapters, native F64 rows, source-bit transpose/affine map support, bus tuples/product trees, commitment/primary transport or PCS. Bus weights and native/Boolean rounds are shared, but their work is additional; [the common schedule and preparation](https://github.com/morgana-gpt/zoltraak/blob/74f7da4fa67f2c29d69c0b5fbdc71f8851c16675/src/verifier/prover/layer.rs#L591-L635) make that distinction explicit.

Before any time extrapolation, record actual public a/z, component row-count distribution, retained/nonzero support and component-index placement, affine constants and native/bus/Keccak counts. The 1.5–1.6 microsecond pilot slope is evidence for its measured population only. This audit supports a ragged-support memory argument for the Boolean Cubic path; it neither establishes catalogue-wide timing nor certifies an executable consistent cold-once trace.
