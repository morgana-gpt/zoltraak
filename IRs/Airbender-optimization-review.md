# Airbender optimization strategies: applicability to the EVM implementation

The attachment is useful as a catalogue of techniques. Its numerical projections
and first-ranked experiment concern **standalone XMSS**, not our EVM execution.
For the EVM, prioritize narrower physical state, a shared integer-product
accelerator, and measured sharing of resource families. Sparse Keccak packing is
a promising subsequent experiment, with different lane patterns for different
EVM hash inputs.

This review uses published source at **bfb602dac63107311ad14c56ac82208141ae709a**.
The attachment targets an older checkout, 90d488d, and several of its source paths
and materialization assumptions have changed. No Airbender implementation benchmark was rerun,
and its timings are not EVM performance estimates. The original source review
was followed by the [frozen protocol-14 XMSS experiment](#measured-frozen-protocol-14-xmss-comparison)
below, on **evm-airbender-review** in a separate worktree. That experiment
changes packing/header layout within the existing verifier; it changes no
program relation or security parameter. It does not import the ongoing EVM
finalization or the newly requested v-spark backend integration.

## What carries over

A **component visit** supplies one physical witness frame. A **port** contributes
a tagged tuple to the shared permutation argument. A **tile** places part of a
component's witness across a power-of-two block of visits in the committed word
table. A component ID does not imply a separate proof: components share one
commitment and common reductions.

Therefore, compare all of the following for the *same execution claim*:

- Compiled Boolean rows, matrix terms and witness words, including the largest
  component and global tensor dimensions.
- Actual visits per component and words transferred through ports. Include
  declarations, finalization and rare-case helpers.
- Actual committed words, written WHIR lanes, domain size and tile descriptors.
- Witness-generation, setup, proving and verification time, and peak memory.

Catalogue sums measure static circuit area. They do not predict execution time
without visit counts. Saving words does not necessarily cross a domain boundary.
Sharing two circuits can improve batching while increasing each visit's work.

The existing [packer][pack] skips empty components, decomposes counts into dyadic
blocks, and transposes directly into packed columns. Its recursive entry point
already supports sparse Keccak inputs and prices tile descriptors. These are
existing mechanisms, rather than new AIR-style chunk proofs to add.

## Classification of all 32 ideas

“Present” means the mechanism exists; it does not claim that every EVM use is
optimal. “Partly present” identifies further work within an existing mechanism.
“Experiment” requires an isolated comparison. “Inapplicable” applies to the
literal construction, not necessarily its broader motivation.

| Idea | Classification | Application and relevant implementation |
|---|---|---|
| O1. Split expensive resources, share within families | Partly present | Opcode components, shared copy kernels and shared pessimistic handling already follow this principle. Measure namespace-parameterized declarations and selected memory-operation sharing; include extra selection work and ports. See [declarations][declarations] and [memory opcodes][memory]. |
| O2. Precompute immutable facts | Partly present | [Code preparation][code] already computes the jump-destination bitmap; [JUMP][jump] reads it. Zero-padded execution code moves repeated EOF work into preparation; that change is being developed separately. EVM code must still be authenticated to its original bytes. |
| O3. Separate logical and physical execution order | Present | [Tuple products][product] and [per-component packing][pack] provide this separation. Resource/control protocols must retain bounded progress, ownership and endpoints: multiset matching alone does not exclude detached cycles. |
| O4. Versioned resources instead of copying registers | Partly present | EVM resource ports already link timestamped memory/stack versions; [memory opcodes][memory] use them directly. Narrowing or packing hot state is useful. Remove repeated bounds only after covering every producer and imported boundary. |
| O5. Sparse touched addresses and batched boundaries | Partly present | [Scratch declarations][declarations] already enforce increasing keys and bind initial/final histories. Sharing namespaces and using batches of 16/1 is being implemented separately. Omitted scratch addresses must retain their zero-default semantics. |
| O6. Commit shared data before common challenges | Present | [The prover][prove] binds program identity, statement/header digest and the witness commitment before the relation reductions. Scheduling can change around this dependency; challenge order cannot be changed as an implementation optimization. |
| O7. Narrow authenticated accelerators | Partly present | [Native Keccak][hash] is already an authenticated component. The full-product BitZ integration is a separate active task. Preserve complete operand/result binding. Do not replace our product argument with characteristic-two additive multiplicity counting. |
| O8. Skip empty families and tune packing | Present | [The packer][pack] skips zero visits and uses actual counts. Investigate descriptor/word tradeoffs on transaction distributions, rather than importing Airbender's fixed row capacity or occupancy formula. |
| O9. Specialize recursion independently | Partly present | [Aggregation][aggregate] carries tensor and Keccak obligations. Application packing and recursive parent costs differ. Full-product native support does not automatically provide a recursive verifier for that accelerator. |
| P1. Encode decisions for their consumers | Partly present | [The decoder][decode] binds selector bits to the selected index. Shared opcode branches can use a constrained operation flag, but must select all affected tuples and semantics. A parity equation alone is insufficient for one-hot selection. |
| P2. Reuse exclusive branch temporaries | Experiment | [DSL lowering][lower] already drops unused physical columns. To go further, use one selected relation and shared slots when branches are exclusive. Reusing a variable name across independently packed components saves nothing. Arbitrarily gating a quadratic relation raises its degree. |
| P3. One addition relation under rewiring | Experiment, low priority | Mathematically ADD and SUB can share a modular-addition relation with operands/results rearranged. This does not imply a large row saving, and ADD/SUB unification was explicitly set aside in the current review. Do not reintroduce it as required work. |
| P4. Derive carries/signs/zero flags where needed | Partly present | [Bounded addition][add] already derives carry bits from the checked words instead of allocating a separate carry word. Further width-specific reuse is valid. Prime-field inverses and integer sums cannot be substituted for XOR-based zero detection. |
| P5. Shared multiplication/division relation | Partly present | [Integer division][integers] already checks advised quotient/remainder using a product relation. The planned ab = c + 2²⁵⁶d backend should replace expensive Boolean full products. Keep remainder bounds, zero-divisor behavior, carries and signed normalization. EVM division by zero returns zero; the attachment's RISC-V all-ones quotient does not apply. |
| P6. Derive limb widths from intermediate bounds | Partly present | [Integer arithmetic][integers] distinguishes integer carries from binary-field operations. Apply the same discipline to gas, memory formulas and hot fields. Bound intermediate sums and final carries, not just inputs. |
| P7. Use the proof field for matching modular operations | Inapplicable to ordinary EVM arithmetic | Native binary-field arithmetic is useful for [the verifier's own field equations][tensor]. It is not multiplication modulo 2²⁵⁶, an EVM ADDMOD/MULMOD modulus, or a curve field. Conversion and integer-range constraints remain necessary. |
| P8. Reuse comparison/control arithmetic | Partly present | Constant wiring and predicates can be reused within a component; [JUMP][jump] already uses a prepared destination table. Seek common bounded predicates. RISC-V instruction alignment and four-byte PC increments do not transfer to EVM bytecode. |
| P9. Share call/lookup slots | Partly present | [Dynamic DSL calls][calls] and fixed [tuple maps][tensor] support constrained target selection. One selected slot can replace exclusive calls if tag, target, payload and activation are all constrained. A terminal event, a missing event and a cancelling inactive pair have different meanings. |
| P10. Shift/logical operations at natural boundaries | Partly present | [Affine slices, rotations and XOR][affine] are already supported. Variable shifts and memory realignment remain candidates for comparing barrel networks with fixed-offset variants. EVM shifts are not masked modulo 256; high shift-count bits must retain their zero/sign-fill behavior. |
| P11. Multiplex ports; isolate subword work | Experiment | [Memory operations][memory] already separate aligned and unaligned cases and preserve untouched bytes. A shared MLOAD/MSTORE flag might improve batching, but can add work to every read. Compare against fixed-offset variants without blindly multiplying component IDs. |
| C1. Inline cheap affine expressions | Present in the current DSL | [Lowering][lower] keeps affine sources and selects physical columns from their actual uses. [XMSS chain headers][chain] now use affine slice/rotate/XOR operations. The attachment's old packed_word-based saving of two words per chain step cannot be assumed on this checkout. Measure remaining materialization in compiled frames. |
| C2. Place data once and reuse it | Partly present | [Column selection][lower], [affine tuple projections][tensor] and [column-wise packing][pack] implement much of this. Packing narrow hot fields reduces physical words; merely removing a host copy changes a different cost. |
| C3. Pair range checks and index tables directly | Inapplicable as a default circuit optimization | Boolean words already consist of bits. Adding a 65,536-entry range table duplicates that guarantee and requires an authenticated lookup mechanism. Small deterministic host routing tables remain an implementation experiment, not a proof of private membership. |
| C4. Amortize extension inversions for additive lookups | Inapplicable literally | The proposed two-query identity belongs to a prime-field additive lookup argument. In characteristic two, two equal additive terms cancel. Our [multiplicative tuple argument][product] preserves multiplicity differently. Sharing expensive challenge-dependent work is useful, but this is not a drop-in relation. |
| C5. Parallel products; open actual dependencies | Partly present | Existing [product reductions][product], [proving stages][prove] and tile openings already avoid AIR next-row linkage. Profile these reductions before changing their data flow; there is no AIR shifted-row opening simply to remove. |
| C6. One dependency model for witness and verifier | Partly present | [DSL kernels and lowering][lower] plus [the witness graph][graph] share source information. EVM Lean netlists also drive both constraints and executable recipes. Native/manual adapters remain boundaries that require checking against the compiled relation, not merely trusting witness output. |
| E1. Match accelerator ABI to state layout | Partly present | [Keccak][hash] uses 25 input lanes and 25 output lanes, with 25 private midpoint lanes added by [packing][pack]. Keep this interface and 24-round proof. Sparse first-block inputs can save committed lanes; Airbender's 649-step microcode is not the appropriate replacement. |
| E2. Reuse arithmetic kernels and decompositions | Partly present | [Shared integer kernels][integers] and affine word operations already permit reuse. The full-product backend should serve multiplication, quotient reconstruction and modular arithmetic. Curve operations still need their actual modulus, canonical ranges and exceptional cases. |
| E3. Fuse host dispatch / reuse Keccak midpoint | Experiment | [Packing][pack] computes the round-12 state in vectorized blocks. Capturing it during initial native execution could remove a pass but retain more memory or lose vectorization. Compare complete execution and packing, with exactly the same proved events. |
| E4. Count, replay into disjoint buffers, bound memory | Partly present | [XMSS production][witness] already counts and merges frames, and [packing][pack] partitions complete columns. The EVM producer should expose the same per-family counts. A streaming/replay implementation needs profiling; use actual counts for data-dependent loops. |
| E5. Overlap stages within a memory budget | Experiment | [prove_owned][prove] already consumes the packed allocation. A bounded queue may reduce peak memory or idle time, but only if profiling shows a useful overlap. Preserve canonical ordering and the commitment barrier. |
| E6. Separate reusable setup and proof-local state | Present; further reuse is an experiment | [The prepared verifier][verifier] caches maps and fold matrices. Report cold setup separately from warm proving. Prefer reusable allocations before retaining transaction-specific witness data; invalidate caches by the actual program/profile/domain. |

## EVM priorities and smallest useful comparisons

### 1. Physically pack narrow hot state and remove residual affine copies

**Expected impact:** high frequency: the control tuple crosses every opcode.
**Evidence:** direct field bounds and compiled frame/tuple descriptions.
**Effort/risk:** moderate; every control producer and consumer must agree.

Use the established gas < 2³² profile and checked stack/memory bounds. A candidate
packs gas (32 bits), stack height (11 bits), and paid memory words (21 bits) into
one carrier. Do not narrow owner IDs, timestamps, PC or code size from the gas
bound alone. Check actual physical frame words as well as tuple words: packing
only an outgoing tuple can leave redundant zero-padded inputs in the frame.

This is a **program/key change**, not a new permutation protocol. Reject a
candidate that merely adds packing equations while retaining all old physical
columns, or that creates ambiguous encodings. The root optimization track is
already evaluating this; attachment experiments must not duplicate or silently
merge it. Its measurements remain separate from this source review.

### 2. Replace Boolean full products with the shared integer-product component

**Expected impact:** high for arithmetic-heavy traces and static heavy-helper
area. **Evidence:** the existing integer-product and quotient reconstruction
paths expose the repeated work. **Effort/risk:** high integration effort; the
accelerator must be tied to committed operands and results.

Start with one existing full-product caller, keeping its public computation and
range/carry checks fixed. Check ab = c + 2²⁵⁶d for a,b,c,d in [0,2²⁵⁶), then
migrate low-product projection and quotient reconstruction. A successful host
multiplication is not proof of this relation. Include the accelerator proof,
openings, adapter words and ordinary call receipt in the comparison.

This is a **backend/proof-format extension** plus a **program/key change** where
callers change. It is not only a witness-generation improvement. A native proof
path and a recursive verification path are separate deliverables. This work is
already assigned to the independent BitZ branch; no change was made here.

### 3. Share declaration families with an explicit weighted-cost comparison

**Expected impact:** clear static-area and component-count reduction; dynamic
benefit depends on resource sizes. **Evidence:** the same key-order and history
checks are repeated across scratch namespaces. **Effort/risk:** moderate;
namespace ownership, initialization and exact final closure must survive.

The independently developed 16/1 scheme is the right initial candidate, but its
short tail matters. The agent's local measurement for 15 keys saves 461 Boolean
rows while adding 182 unpadded port words, including the anchor. For
J = rows + λ·port_words, that case improves only for λ < 461/182 ≈ 2.53.
If area is measured in Boolean matrix terms instead, the reported saving is
8,786 terms, so the coefficient threshold has different units and is ≈48.27
terms/word. These are **local candidate measurements, not published integrated
results or transaction timings**. Compare representative resource-size counts
before adding more batch-size components.

This is a **program/key change** using the existing tuple-product protocol.
It does not justify merging immutable node buffers or journal families that
have different initialization and grouping rules.

## Sparse Keccak: promising, but the XMSS lane mask is not generic EVM

The attachment's leading experiment was tried separately below. The
[aggregate implementation][sparse] already groups complete 50-word frames and
uses sparse tile descriptors; [standalone XMSS solve][witness] still calls the
dense packer. The source-path distinction motivated the trial. The attachment's proposed
1,400-signature threshold is not supported by the current registry/count model
below and is not an EVM performance estimate.

For EVM hashing, derive a mask from the *sponge state supplied to the permutation*:

- An initial full rate block has 17 rate lanes and eight zero capacity lanes.
- An initial short address/key hash or the 85-byte CREATE2 preimage can have
  additional zero rate lanes, with the delimiter and final padding retained.
- After one permutation, all 25 state lanes can be nonzero. Code, memory and
  trie hashing continuations cannot reuse an initial-block mask indiscriminately.

The smallest trial should classify actual first-block calls in one transaction,
check every omitted lane, move complete input/output frames together, and retain
all 25 outputs and all 25 midpoint lanes. Use a header/layout policy consistent
with the public count information. Measure committed words, tiles, written
lanes and total proving time around actual domain boundaries.

This appears expressible using the existing sparse tile machinery, so it is a
**packing/header change** rather than a new Keccak relation. Existing-verifier
compatibility must still be demonstrated by complete dense/sparse proofs.
Reject it if nonzero lanes would be omitted, descriptors outweigh the saved
work, or layout selection requires unsupported geometry. No sparse EVM proof
or timing was produced in this review.

## Measured frozen protocol-14 XMSS comparison

### Definition 1. Keccak witness frame

One Keccak-f invocation has a 25-lane input state and a 25-lane output state;
each lane is a 64-bit word. Its **Keccak witness frame** is the complete
50-word vector `(output[0..25], input[0..25])`. Packing additionally computes
and commits all 25 lanes of the state after twelve rounds. The existing
native proof checks both halves of the complete 24-round permutation.
The component's full input/output call tuple is retained.

### Definition 2. Sparse packing policy

The current XMSS short-hash inputs keep lanes 0 through 10 and lane 16.
Every omitted input lane, 11–15 and 17–24, is checked zero. For this fixture
family, n signatures produce 100n Keccak frames and a public short-call budget
of 92n, taken from the existing statement's component counts. These replace
the attachment's older 186n/170n workload; those counts are not interchangeable.

The existing verifier's geometry allows complete dyadic instance blocks
corresponding to set bits in the Keccak population. Descending block sizes
are selected when they fit the remaining public budget. The
[checked general entry point](../src/verifier/prover/pack.rs) moves whole
[Keccak witness frames](#definition-1-keccak-witness-frame) to those blocks,
checks every omitted lane and invokes the ordinary **price-0** packer.
All 25 output and 25 midpoint lanes remain committed for every invocation.
The recursive price-192 wrapper remains separate and unchanged.

### Measurements and binding

The [harness](../examples/xmss_packing.rs) uses the unchanged single-layer XMSS
program and upstream-derived valid signatures. Only the final Merkle sibling
varies across these fixtures; component-count proportions are fixed for this
family. Both layouts use the identical program ID, public statement, private
fixtures, RMFE16 profile, protocol version 14, 125-bit security setting and
log-inv-rate 1. The default XMSS solve path remains dense.

Each table entry is **one full proof per layout/count**, in separate serial
processes, with two worker threads, release thin LTO and LeanVM Jemalloc.
The machine was an AMD EPYC 7443P; rustc was 1.98.1. These are frozen old-backend
baseline measurements, separate from v-spark integration and EVM execution.
They do not establish a statistically significant speedup.

| Signatures | Selected sparse calls | Live words, dense → sparse | Written words, dense → sparse | Tiles | Proof bytes |
|---|---:|---:|---:|---:|---:|
| 1 | 68 | 13,272 → 12,388 | 13,312 → 13,312 | 100 → 102 | 105,369 → 105,881 |
| 5 | 452 | 66,344 → 60,468 | 67,584 → 61,440 | 184 → 188 | 152,217 → 189,713 |
| 44 | 304 | 583,796 → 579,844 | 589,824 → 589,824 | 179 → 182 | 199,073 → 199,809 |
| 45 | 4,116 | 597,064 → 543,556 | 606,208 → 557,056 | 237 → 240 | 201,433 → 197,521 |
| 64 | 4,352 | 849,156 → 792,580 | 851,968 → 802,816 | 100 → 102 | 228,513 → 222,785 |

| Signatures | Prove seconds, dense / sparse | Verify ms, dense / sparse | Honest peak RSS MiB, dense / sparse |
|---|---:|---:|---:|
| 1 | 2.079 / 2.096 | 18.58 / 18.62 | 27.3 / 27.2 |
| 5 | 2.619 / 2.626 | 19.07 / 18.86 | 30.7 / 30.9 |
| 44 | 15.207 / 15.181 | 20.13 / 20.12 | 76.9 / 76.3 |
| 45 | 15.303 / 15.207 | 20.27 / 20.20 | 75.9 / 76.9 |
| 64 | 20.691 / 20.570 | 20.00 / 19.98 | 93.3 / 97.0 |

The base PCS stack domain stays 2¹⁶ words for count 1 and 2²⁰ for 44/45/64,
in both layouts. At count 5 it decreases from 2¹⁷ to 2¹⁶. The inverse-rate
parameter stays 1. Counts 1 and 44 save live words but write the same number
of WHIR lanes and have larger proofs; 45 and 64 write three fewer lanes and
have smaller proofs. At count 5, written words decrease but the smaller
domain changes the lane count from 33 to 60 and the proof grows by 37,496 bytes. Even this actual
domain reduction gives no wall-time improvement in the reported sample.
Together these samples show no substantial wall-time improvement. The
separately supplied header is not included in proof bytes; its JSON size is reported as diagnostic data rather
than a canonical wire encoding.

All ten honest proofs were accepted by the **existing verifier**. Changing
a public claim word made each proof reject. A separate count-1 adversarial
case moved an honest dense-input Keccak frame into a selected sparse block,
removed its nonzero input columns, and retained every other component,
the full call tuples, all outputs and all midpoints. The unchanged prover
produced a 105,697-byte proof; the existing verifier rejected it. The checked
host entry point separately rejected an unsafe all-inputs-sparse policy.
The verifier result is therefore distinct from the host's zero-lane check.

The [CSV](Airbender-xmss-packing.csv) separates solve, pack, prove and verify
timings and RSS snapshots. The [full measurement record](Airbender-xmss-packing.json)
contains program/statement/fixture hashes, counts, all domain dimensions,
proof hashes and negative-case results. No EVM first-block proof was added:
EVM classifications need their own public budgets and input-state checks;
these XMSS timings supply no generic EVM speed claim.

### Public-count model; large counts were not proved

The measured component widths give exactly **13268n + 4** dense live words
for this fixed-fixture family. If s(n) is the selected dyadic population,
sparse packing uses **13268n + 4 − 13s(n)**. The
[count-model script](../scripts/model_xmss_packing.py) checks the formula and
written-domain geometry against every measured layout before sweeping counts.
It does not run a proof or predict timing.

The current model predicts a 2²⁵ → 2²⁴ base PCS-domain reduction for counts
1265–1310. At 1311, a new 131,072-instance block exceeds the 120,612-call sparse
budget, so only 28 calls can be selected. At 1400, only 8,928 calls are
selected: live words are 18,575,204 → 18,459,140, while both layouts retain a
2²⁵ base domain and 18,874,368 written words (36 WHIR lanes). Thus the
attachment's headline 1400 threshold does not transfer to this checkout.
The domain-window result is a **model only**, not a measured speedup or a
claim of halved total proving work. No 1265/1310/1311/1400 proof was run.

### Reproduction

Build on this isolated branch, not the changing EVM/v-spark branch:

```sh
cargo build --release --locked --features bench --example xmss_packing -j 2
mkdir -p .local/airbender
for n in 1 5 44 45 64; do
  target/release/examples/xmss_packing --layout dense --count "$n" --threads 2 > ".local/airbender/dense-$n.json"
  target/release/examples/xmss_packing --layout sparse --count "$n" --threads 2 > ".local/airbender/sparse-$n.json"
done
target/release/examples/xmss_packing --layout sparse --count 1 --threads 2 --negative > .local/airbender/sparse-1.json
python3 scripts/model_xmss_packing.py
```

## Decisions

Keep the ongoing width, padding, declaration and product work as the main EVM
pass. The separate sparse-XMSS experiment above establishes existing-verifier
compatibility without a general speedup result. An EVM initial-block experiment
remains separate work after actual call classification and backend integration.
Treat host streaming/midpoint reuse as secondary profiling work. Do not
import prime-field LogUp, large byte-range tables, RISC-V exceptional arithmetic,
or XMSS-specific WOTS specialization into the EVM implementation.

The next review milestone should report one admitted transaction's component
visit histogram, packed witness geometry, proof/verification result and memory
use. Keep the same external claim and proof parameters for the comparison.
No new example theorems or Boolean-baseline proof campaigns are needed.

[pack]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/verifier/prover/pack.rs#L6-L235
[prove]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/verifier/prover/mod.rs#L33-L102
[product]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/verifier/product.rs#L8-L42
[tensor]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/verifier/program.rs#L9-L129
[verifier]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/verifier/mod.rs#L66-L99
[aggregate]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/verifier/mod.rs#L118-L149
[lower]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/dsl/lower.rs#L118-L215
[decode]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/dsl/mod.rs#L425-L444
[add]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/dsl/mod.rs#L543-L579
[affine]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/dsl/typed_backend.rs#L437-L461
[calls]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/dsl/program.rs#L189-L235
[graph]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/dsl/witness_graph.rs#L219-L292
[chain]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/programs/xmss_dsl/circuit.rs#L236-L259
[witness]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/programs/xmss_dsl/witness.rs#L212-L270
[sparse]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/programs/aggregate/merkle.rs#L29-L82
[hash]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/programs/evm/hash.rs#L8-L33
[integers]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/src/programs/evm/integers.rs#L12-L125
[code]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/ZoltraakEVM/ZkEvm/Circuit/CodeLoading.lean#L133-L175
[jump]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/ZoltraakEVM/ZkEvm/Circuit/Jump.lean#L12-L55
[memory]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/ZoltraakEVM/ZkEvm/Circuit/MemoryOpcodes.lean#L1-L70
[declarations]: https://github.com/morgana-gpt/zoltraak/blob/bfb602dac63107311ad14c56ac82208141ae709a/ZoltraakEVM/ZkEvm/Circuit/Declarations.lean#L10-L58
