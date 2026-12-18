# Experimental word chiplets: design and implementation map

This experimental backend keeps committed component values and both transport layouts in 64-bit words. A fixed collection of chiplet protocols checks the nonlinear relations after public field-linear transport. The existing v14 backend remains available. The goal includes the complete EVM connection and matched complete-proof benchmarks; those are not finished by the first correctness milestone below.

## Definition 1. Word and word register

K = GF(2⁶⁴) uses the polynomial basis modulo X⁶⁴ + X⁴ + X³ + X + 1. One **word** is one element of K, encoded by one `u64`. Its bits also give its unsigned integer interpretation. Integer multiplication and K multiplication are different operations. E = GF(2¹²⁸) is the challenge field; an E element has two K coordinates.

A **word register** is one committed word in a component frame. A checked width w means that its unsigned value is below 2ʷ. A width annotation requires a constraint. It is not a witness-generator promise.

## Definition 2. Component and chiplet

A **component** is one execution-program relation with named input/output word carriers and resource/call ports. The new word DSL defines its body directly; the old Boolean component body is a comparison baseline, not an input to pattern recovery. A **chiplet instruction** is a local arithmetic relation invoked by that component. It does not create an opcode-dispatch component or another execution step.

A **chiplet family** has a fixed word-port interface and a batch proof reducing its relation to authenticated functionals of those words. A native predicate is its semantics, not its proof. Public modes such as an addition chain's first/final-limb flags belong to the authenticated instruction description.

The current arithmetic registry has seven batch tags in six families: FieldMul64, And64, AddCarry64, NarrowMul21, two Mask64 conventions and CodeByte. Permutation and accelerator adapters extend that arithmetic core. The families are:

| Family | Word-level relation | Current implementation status |
| --- | --- | --- |
| FieldMul64 | a · b = c in K | [RS64 reduction](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/src/word_chiplets/rs64_field.rs#L1-L30) and complete shared-commitment proofs work. |
| And64 | c = a AND b, bitwise | [Boolean RS64 reduction](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/src/word_chiplets/and64.rs#L82-L125), local bit-to-word bridge and complete shared-commitment proofs work. |
| AddCarry64 | One five-port relation: a, b, sum, outgoing carry and initial residual | Executable reduction uses 64 carry products plus one linear residual-bit check. The uniform relation runs through the shared commitment; carry/residual upper bits are unrestricted. |
| NarrowMul21 | Bounded integer product, initially 21 × 21 → 42 bits | Dedicated local RS64/GKR reduction and complete shared-commitment integration run, including checked operand/result widths. |
| Mask64 | Checked low-prefix or left-retained mask for an amount below 64 | Six affine folds enforce 63 Boolean products with no committed power or intermediate-mask words; both modes run through the shared commitment. |
| CodeByte | Select one byte from four word carriers at a checked byte index | Five local mux stages, 248 products; its six raw ports run through the shared commitment. |
| Permutation | Equality of produced/consumed word tuples | Mandatory typed tuple matching runs through paired K images, product-tree GKR and the shared committed-word opening. RAM and call protocols still need explicit source adapters. |
| Keccak | Existing permutation relation | Existing specialized protocol; adapter to the new transport remains to implement. |
| BigMul256 | Existing full-width integer product relation | Existing specialized protocol; adapter to the new transport remains to implement. |

Range, fixed shifts, slices and sign extension are initially DSL constructions over these families. They do not require a separate WordTransform proving family. Variable shifts lower to Mask64, And64 and FieldMul64. The dedicated Boolean shifter is retained in frozen comparison artifacts. Code-byte selection remains one shared local Boolean family. Global component frames remain word-valued in both constructions.

## Definition 3. Public word transport

Let W be the compact committed word table. Public component visit counts and the program key determine a primary layout T₁, an affine universal matrix M(γ), and a secondary layout T₂. The logical chiplet inputs are D = T₂(M(γ)(T₁W)). Ordinary image coefficients are in K. E-valued tuple-compression images are represented by two K rows; no challenge bits are discarded.

Each secondary image belongs to one invocation port. Repeated logical values may have separate image rows, but routing must be a public bijection on the declared rows. Live counts and padding are public. Affine constants apply to live visits only. Transport padding is zero; a relation with a different neutral element must explicitly use its live-prefix mask or its declared neutral extension.

The prover can fuse matrix application with secondary gathering. Public tiling does not require another full intermediate image copy. The [first implementation](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/src/word_chiplets/tiling.rs#L251-L318) already does this for the initial layout.

The current layout uses aligned dyadic rectangles in local-word and visit coordinates, with word-valued primary cells. The primary and secondary blocks are packed largest first with deterministic ties. The verifier contracts rank-one word functionals against public tiles without enumerating visits. This replaces the first milestone's linear-time verifier. The default closing path materializes its final compact weight vector; an opt-in factored path transports supported additive functionals directly into the PCS basis. The [opening specification](Word-chiplet-opening.md) defines both paths and their costs. Full EVM performance remains unmeasured.

## Definition 4. Proof transcript and word-opening obligation

The proof binds the program, public counts and layout convention, commits W, and takes its OOD sample before drawing chiplet checking challenges. Opcode result words are already committed. A gamma-dependent permutation accumulator either reduces through a product-tree/GKR proof to the committed ports, or needs a separate commitment after gamma and before its own checking challenges.

Each chiplet reduces to a linear functional on K-valued image words. Once all family claims are fixed, fresh E batching weights combine them. Transpose the result through T₂, M(γ) and T₁, move the known affine constant to the target, and authenticate the resulting word claim against W.

The [shared session](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/src/word_chiplets/word_opening.rs#L57-L100) enforces the initial commitment order. The [prototype composition](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/src/word_chiplets/protocol.rs#L112-L179) runs FieldMul64 and And64 on that same transcript. Independently proving a chiplet and committing its inputs only afterwards is not this protocol.

### Boolean chiplet boundary

Raw bit-slice functionals are not K-linear. The [local bridge](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/src/word_chiplets/bit_bridge.rs#L28-L110) first turns them into word functionals. For slices sᵢ = Σᵤ eq(r,u) bitᵢ(Dᵤ) and an additive map Φ, the identity is Σᵢ XⁱΦ(sᵢ) = Σᵤ Φ(eq(r,u))Dᵤ. Port scales stay inside Φ: generally Φ(αv) differs from αΦ(v).

And64 packs the 64 bit positions within a word into RS64's low coordinates. Original words are already packed inputs; no global N × 64 bit transpose is needed. It sends and checks 64 slice evaluations directly, then performs the local bridge. FieldMul64 instead interpolates 64 K-valued invocations, uses random E weights on all high pack coordinates and performs six low-coordinate normalization rounds. The Boolean protocol's 128 fixed GF2-independent weights are invalid for general K-valued residuals.

The current implementation completes the local native and Boolean reductions first, then combines their terminal word functionals against W after matrix transposition. Default mode uses a preliminary quadratic sumcheck; opt-in factored mode supplies the transported coefficient functional directly to the PCS. Both perform terminal-opening batching. Shared rounds between the ring-switch terminal check and native constraint sumchecks remain unimplemented. The proposed common-round scheduler must align the public word-record axes and phase transitions. It will combine full round polynomials under fresh batching challenges; a Gruen-factored prover computation must be expanded before combining responses. The grand-product adapter is integrated with the shared word opening. The [common-round schedule](../docs/word-chiplets-common-round-schedule.md) specifies the proposed axes, padding and transition barrier; benchmark work currently has priority over implementing that scheduler.

## Definition 5. Addition, shifts and narrow multiplication

For an addition limb, define k = a XOR b XOR sum and g = ((a XOR k) AND (b XOR k)) XOR k. The uniform five-port relation requires the low 63 bits of g to equal k >> 1, bit 63 of g to equal bit 0 of the outgoing word, and bit 0 of the initial-residual word to equal zero. These are 64 Boolean products and one linear bit check. Upper bits of the outgoing and residual words receive no relation or range constraints.

The compiler supplies initial residual = k XOR expected_carry on the first limb and zero on interior limbs. That first/interior choice is public source structure; it is not a witness-selected enable. Nonfinal outgoing words are affine views of the next limb's k. Checked final arithmetic uses a public outgoing literal; modular final arithmetic has one internal outgoing-carry carrier whose low bit is discarded afterward. Subtraction uses a + NOT b + 1, with expected first carry one. No independently committed per-bit carry vector is needed.

A four-limb modular operation has twelve data words plus one internal final-carry word and twenty derived image words. The residual image needs no new primary word. Its logical one-bit check does not imply that the present transport physically stores less than a full u64 image.

For a fixed 0 ≤ h < 64, right shift r = a >> h is enforced by And64(a, highMask(h), Xʰ·r). Left shift r = a << h modulo 2⁶⁴ is enforced by And64(a, lowMask(64−h), X⁻ʰ·r). The actual shifted value satisfies the equation, and multiplication by a nonzero field coefficient is injective, so the result is unique. These are AND checks with field-linear image coefficients, not a claim that shifts themselves are K-linear. Empty/full-width cases are handled explicitly.

The selected variable-shift lowering checks the mask by six affine folds and then uses word AND and field multiplication. For right shift, let m = 2ᵃ−1 and p = 1 + (X−1)m = Xᵃ. Enforce c = v AND NOT m and p·r = c. For left shift, use m = 2⁶⁴⁻ᵃ−1 and p = X⁶⁴⁻ᵃ; enforce c = v AND m and p·r = X⁶⁴c, where X⁶⁴ has word encoding 0x1b. Both handle a = 0 explicitly through these same identities. No independently committed power word is required. Full EVM shifts must also check the high amount limbs, select neighboring 64-bit limbs and preserve the amount ≥ 256 zero/sign behavior.

The current direct memory-growth source uses two exact 21-bit squares and their difference. An alternative difference-product formulation has factors d = n−o of 21 bits and n+o of 22 bits. Set m = floor((n+o)/2) and e = (n+o) mod 2. Then d(n+o) = 2dm + ed. The midpoint still fits 21 bits, and ed is a checked bit select. The [Lean bounds and identity](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/ZoltraakEVM/ZkEvm/Experimental/MemoryWidth.lean#L43-L58) justify one 21 × 21 multiply without assuming the candidate extent is affordable. The separate affordability lemmas retain their explicit gas hypothesis. See [the full multiplication inventory](Experimental-word-multiplication-widths.md).

## Definition 6. Canonical word DSL and component rewrites

The [canonical Word DSL](Word-DSL.md) is the source of the experimental component implementations. Its operands are F64-affine expressions over named word registers. Nonlinear instructions have explicit result registers, deterministic witness-generation rules and a declared chiplet relation. Additional assertions and resource/call ports use the same word vocabulary. Only implemented primitives may enter an executable program.

Packed optimistic ADD/SUB/AND/OR/XOR, memory-growth arithmetic, POP, JUMPDEST, STOP, the shared fault target and pooled DUP/SWAP are authored directly in this DSL, with shared word/byte operations. This avoids preserving inefficient expression structure from the Boolean implementation or relying on a recognizer that matches an old source body. The initial operation-preserving legacy exports and ABI comparisons are baseline tools, not the canonical runtime.

Source traces contain the declared input/result words. Compiler-owned modular carry words are unnamed physical auxiliaries and are excluded from source names, source traces and output expressions. ADD/SUB have 37 physical words, 36 source-trace words and 73 raw image words; AND/OR have 36/36/65, XOR 32/32/53, and memory growth 25/25/92. The generic Lean interfaces describe intended soundness, completeness and exact word/port binding obligations. Formal correctness and legacy-equivalence proofs are outside the current implementation pass. The pass covers the DSL, executable chiplet protocol, EVM rewrites and matched measurements. See [the DSL transition plan](Experimental-word-DSL-migration.md).

## Core claims to establish

1. Exact transport: for every committed W and image functional λ, λ(D(W)) equals the transposed functional on W plus the known affine constant.
2. Conditional proof composition: authenticated word-opening obligations and valid local chiplet reductions imply all declared component relations, with each reduction's error term accounted for. This includes the extra random-point linear checks used by addition boundary modes.
3. Source lowering: each source word instruction has a sound and complete lowering preserving its widths, results and resource/call ports.
4. Experimental execution: applying the source lowering and shared proof protocol to the EVM program preserves the existing admitted-message statement. Measure complete proving on matched workloads.

The generic interfaces state these obligations. Formal soundness and EVM equivalence proofs are outside this pass; the implementation does not claim those theorems.

## Evidence and remaining work

At source commit `1b8d3deb3a59b363b34b74a8842da2ff8c11db92`, 27 complete FieldMul64/And64 proofs verify, including a mixed-family program, zero/ragged counts, public affine constants, nonunit field coefficients, multiple components and counts through 8,193. The harness rejects 130 invalid-product, matrix/count, routing, trailing-data and allocation-bound controls. Separate word-opening controls also reject changed targets, witness words and padding claims. [Recorded results](../benchmarks/word-chiplets/first-proof-result.json) and [actual Cargo artifact hashes](../benchmarks/word-chiplets/first-proof-manifest.json) retain this milestone. These are correctness runs, not a performance benchmark.

The word exporter matches all full output vectors and legacy ABIs on 84 boundary cases. This executable evidence supplements the source inspection; it is not a legacy-equivalence theorem. The generic WordIR and memory-width modules were checked with Lean 4.36.

At [the arithmetic integration milestone](../benchmarks/word-chiplets/arithmetic-proof-result.json), 52 additional complete executions run covering every addition boundary mode, affine-linked 256-bit sums, NarrowMul21 and both Mask64 conventions. It rejects 165 changed-sum, carry-boundary, range, mask and trailing-data controls. The original 27 FieldMul64/And64 executions and 130 controls also pass with the dyadic verifier. The [shared transform integration](../benchmarks/word-chiplets/transform-proof-result.json) adds 12 executions and 21 rejected invalid result/index controls. These counts describe executable correctness checks, not formal proofs or performance gains.

The [current migration inventory](Experimental-word-DSL-migration.md) tracks the direct EVM source families. Generic permutation/resource linking and non-heavy 256-bit transforms are implemented; complete resource protocols, accelerator adapters, the common-round scheduler and full EVM execution remain incomplete. Current integration includes connected copy jobs and a declaration-backed PUSH0/ADD/STOP fragment. These do not establish arbitrary EVM execution.

The immediate protocol target is complete homogeneous-batch proving comparable to the matched standalone Rs64 baseline, including commitment and opening. Fragmented-source comparisons must retain their logical workload and report kernel groups, PCS basis bytes, padding, both tilings and fused matrix/gather costs. The [shared-basis diagnostics](../benchmarks/word-chiplets/results/2026-12-18-shared-basis/README.md) preserve both gains and the unresolved uneven-fragment regression. EVM migration must separately audit carrier duplication and unnecessary full-word bounds; fewer Boolean constraints do not by themselves establish better word packing.

Once this path is reasonably optimized and the execution components are connected, the authorized next scope is transaction-signature admission and complete execution-block validation. Their statement must bind transaction bytes, chain/fork configuration, initial/final state roots, receipts and gas accounting. Successful local chiplets or tuple matching do not yet establish those properties. Consensus-layer validation is a separate statement and is not claimed here. Formal equivalence proofs remain outside the current implementation pass.

## Measurements in progress

The protocol benchmark holds per-family logical work fixed while varying its distribution over source components: one active source, balanced sources, many small sources, skewed sources and additional unvisited sources. A separate family-skew experiment measures the remaining effects of different intrinsic family costs and per-family padding. Dense chiplet occupancy is reported rather than inferred from source component counts.

The production linear layer evaluates each affine row directly into its secondary chiplet-port location. Its measured cost includes matrix evaluation and secondary gathering together. Separate diagnostics measure primary layout construction, primary packing, secondary-plan construction, matrix-only evaluation and gathering of precomputed images. Those unfused reference measurements identify costs; they are not added together and reported as the cost of the fused production path.

Complete prover wall time includes return-time cleanup. The diagnostic internal profile samples its total before local buffers are released, so benchmark reports include the outer wall timer and the cleanup tail explicitly. Warm-up, worker counts, allocator, per-round witness salt, proof verification and retained artifact hashes accompany the measurements.

## Uniform arithmetic checkpoint and measured optimization

The uniform single-addition checkpoint ran 67 complete arithmetic/WHIR case groups plus two accepted changed-upper-carry executions. It included the first six direct canonical EVM source bodies and both semantic shift constructions. The subsequent control-family checkpoint adds POP, JUMPDEST, STOP and the shared fault target; see [its local validation record](../benchmarks/word-chiplets/control-family-validation.json). [Pooled DUP/SWAP](../benchmarks/word-chiplets/stack-family-validation.json) then adds two source bodies covering all sixteen depths in each family. These are twelve direct source bodies, not the complete EVM. Wrong low carry bits reject while changed upper bits preserve the named source trace. [Uniform execution results](../benchmarks/word-chiplets/single-add-execution.json) and [native source-trace checks](../benchmarks/word-chiplets/canonical-single-add-validation.json) record this checkpoint. Resource/call tuples are still metadata in these local executions; global bus matching remains separate work.

The controlled mock optimization reduced equal-mix complete proving from 370 to 129 ms and a field-dominant case from 983 to 152 ms. Twenty-two retained proof files were byte-identical across the implementation change; all 88 optimized executions verified. See [the full load/tiling comparison](../benchmarks/word-chiplets/results/2026-12-18-native-weights/README.md). The [matched shift comparison](../benchmarks/word-chiplets/shift-results-native-weights-v1/README.md) measured 58–62 ms for mask-based shifts versus 126–137 ms for the Boolean baseline at 65,536 shifts. These results cover their named mock workloads, not full EVM throughput.

The permutation adapter now implements mandatory typed tuples, post-commit full-extension challenges, paired K image rows, identity-padded product trees and terminal word-opening obligations. The containing WordProgram binds the templates, counts, schemas and public boundaries in its key before commitment and challenge sampling, and authenticates both returned paired-word claims through the same W and WHIR opening as arithmetic. [The integration record](../benchmarks/word-chiplets/word-permutation-execution.json) contains 13 accepted equal/unequal-side cases and 51 rejected controls, including a changed tuple whose local AND result remains valid. [The retained artifact manifest](../benchmarks/word-chiplets/word-permutation-manifest.json) identifies the exact runtime. This establishes executable finite-tuple matching, not RAM semantics or call termination. Calls still need explicit argument/result projections; source resource and call ports do not automatically acquire protocol semantics. The [DSL linker](Word-DSL-linking.md) now translates their explicit tuples and helper projections into this matching layer.

The [final-opening profile](../benchmarks/word-chiplets/opening-results-v1/README.md) separates table preparation, quadratic word sumcheck and WHIR. Exact preallocation reduces the equal mock's two sumcheck-table capacities from 40 to 32 MiB while preserving proof bytes; it does not show a consistent proving-time gain. These measurements use the current uniform-Add registry and should not be conflated with the earlier three-word mock-add fixture.

The [first matched old-RCS/Rs64 comparison](../benchmarks/word-chiplets/results/2026-12-18-old-new-add/README.md) is mixed. For the same nonoverflowing 64-bit addition relation, authenticated entry tuple, 3N+1 primary words and commitment/security settings, complete proving is old/new 24.51/13.81 ms at 4,096 additions and 39.59/54.93 ms at 65,536. Three measured repetitions establish preliminary observations, not a general speedup; the larger case regresses. The earlier 370→129 ms and 983→152 ms figures compare two implementations of the new framework.

The direct arithmetic catalogue now has 34 conformations covering 17 non-heavy opcodes. The actual exported sources match 1,620 independent opcode-reference cases, with exactly one admitted conformation per case; a complete aggregate chiplet/WHIR proof covers every body. A second aggregate covers the shared two-word byte-window fragment. [The validation record](../benchmarks/word-chiplets/arithmetic-migration-validation.json) states the corpus, rejected controls and remaining heavy-operation blockers. The combined exporter replaces the original five arithmetic bodies with this catalogue and retains memory, control and pooled stack families. Resource protocols, heavy arithmetic and accelerators remain incomplete.

[Linked DSL execution](../benchmarks/word-chiplets/dsl-link-execution.json) verifies two helper-call conformations with different private-advice layouts and a direct three-ADD/STOP fragment with internal control/stack/code matching. The fragment anchors six initial and six final tuples, ending at stack [10] and gas 91. The harness accepts three complete linked proofs and rejects six malformed linked proofs plus two invalid directories. This is a boundary-controlled fragment, not a transaction/world-state proof. [The exact runtime manifest](../benchmarks/word-chiplets/dsl-linked-manifest.json) identifies its source and artifacts.

The [padding and paired-stage investigation](../benchmarks/word-chiplets/results/2026-12-18-old-new-add/paired-trace/README.md) found equal primary/PCS geometry at 65,536 additions and only 21 secondary padding words. The new path nevertheless spends about 18 ms constructing dense coefficients and closing its full-primary product, compared with about 3 ms for the old contraction and initial tiling in the separate traced execution. The two closing F128 tables alone occupy 8 MiB. A direct factored opening is being investigated to remove that extra path; the remaining PCS timing difference is not yet causally explained.

The [getter checkpoint](../benchmarks/word-chiplets/getter-family-validation.json) adds pooled hot and environment bodies, bringing the exported source catalogue to 43 bodies. Checked finite-set polynomials and affine Lagrange selectors select the dynamic opcode; the generator has no trusted host-only membership test. These remain local source/protocol results while resource-provider and full-transaction integration continues.
