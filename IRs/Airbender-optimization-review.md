# Airbender optimization strategies: applicability to the EVM implementation

The attachment is useful as a catalogue of techniques. Its numerical projections
and first-ranked experiment concern **standalone XMSS**, not our EVM execution.
For the EVM, prioritize narrower physical state, a shared integer-product
accelerator, and measured sharing of resource families. Sparse Keccak packing is
a promising subsequent experiment, with different lane patterns for different
EVM hash inputs.

This review uses published source at **bfb602dac63107311ad14c56ac82208141ae709a**.
The attachment targets an older checkout, 90d488d, and several of its source paths
and materialization assumptions have changed. No Airbender benchmark was rerun,
and its timings are not EVM performance estimates. Current optimization work
on other branches is described as work in progress, not as published results.
Attachment-specific experiments belong on **evm-airbender-review**, in a separate
worktree. This review does not change a circuit, witness format or proof protocol.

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

The attachment's leading experiment is still worth a separate trial. The
[aggregate implementation][sparse] already groups complete 50-word frames and
uses sparse tile descriptors; [standalone XMSS solve][witness] still calls the
dense packer. That source-path distinction remains real. The proposed 1,400
signature threshold crossing is a projection for that workload, not a measured
EVM saving or an expected speedup.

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

## Decisions

Keep the ongoing width, padding, declaration and product work as the main EVM
pass. Add sparse *initial* Keccak packing as a measured experiment on the separate
branch. Treat host streaming/midpoint reuse as secondary profiling work. Do not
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
