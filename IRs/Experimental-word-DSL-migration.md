# Operation-preserving word DSL for the chiplet experiment

This is a migration proposal for the experimental protocol. Chiplet family selection remains subject to the requested design review. The [generic Lean interface](https://github.com/morgana-gpt/zoltraak/blob/1b8d3deb3a59b363b34b74a8842da2ff8c11db92/ZoltraakEVM/ZkEvm/Experimental/WordIR.lean#L1) is published in `ZkEvm.Experimental.WordIR`; it describes compiler obligations, not a completed protocol or EVM lowering.

## Definitions

A **word carrier** is one 64-bit value in the primary committed component frame. A **width** is an integer from 0 through 64. A carrier has width w when its unsigned value is smaller than 2ʷ; width zero means zero. A width annotation must be enforced by the component/chiplet relation. It cannot be a promise made only by the witness generator.

A **word register** names a carrier. A **word-affine expression** is a constant plus an F64-linear combination of existing registers. F64 addition is XOR in the chosen binary encoding. Such an expression can become a universal-matrix image without allocating a new committed register.

A **chiplet instruction** has a public operation, word-affine arguments and new result registers. A **component body** is a straight-line sequence of these instructions. This does not introduce component calls or call receipts: local arithmetic instructions are collected into the relevant dense chiplet through secondary tiling. Existing execution/resource/callee ports remain word tuples.

A **trace** contains every instruction's result words. The compiler must bind those results to the primary committed frame, bind input/output widths, and prove the source/target relations agree. An unconstrained advice function is not a lowering witness. The proposed Lean `LoweringWitness` therefore requires a target-frame projection, a decoded trace, exact binding of input/result words, and local soundness/completeness.

## Why a second exporter is needed

The [current Lean exporter](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/Export.lean#L10-L31) accepts BVExpr, invokes BitVec.bitblast and exports only constants, XOR and AND. The integer/field operation distinction and the identity of additions, slices and narrow products are gone by the JSON boundary. The [Rust importer](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/src/programs/evm/circuit.rs#L220-L274) reconstructs bit references and repacks outputs. Recovering selected patterns after this step is useful for fallback compatibility but is not a dependable primary compiler design.

Add a versioned word-operation representation alongside the old Boolean-netlist representation. It should carry component names, input/result widths, word-affine expressions, explicit operation nodes and the existing resource/call ports. Both Lean builders and the Rust DSL should emit the same abstract operation vocabulary before final relation lowering. The experimental backend consumes the word representation directly. Boolean fallback remains an explicit local chiplet instruction; it must not expand an entire word component back into a global Boolean frame.

The Rust DSL already has a typed component API and a staged word witness program, so retain its advice/call scheduling. Add an operation-preserving backend implementation instead of routing the experimental backend through the existing Boolean-row accumulator. Distinguish `field_mul64` from `integer_mul_narrow`: existing `Builder.mul64` is field multiplication, not integer multiplication.

## Required word operations

| Source operation | Word-level treatment | Committed results and obligations |
| --- | --- | --- |
| XOR, NOT | F64-affine image; NOT is XOR with the all-one word | No nonlinear result register is required solely for the affine expression. |
| Field multiplication | Field-product chiplet | Product word; F64 multiplication semantics. |
| AND; OR; select | Bitwise chiplet; OR = XOR plus AND; select(flag, yes, no) = no XOR (mask(flag) AND (yes XOR no)) | Result word; a select flag must be canonical 0/1, distinct from its all-bit mask. |
| Modular addition | Add chiplet over 64-bit limbs | Result word per limb; derive internal carry vector from a XOR b XOR sum. Public chain boundaries bind carry propagation. |
| SUB, LT, GT, signed comparisons | Reuse add chain, complement and carry-out view | SUB uses a + NOT b + 1. LT must bind the final carry/borrow bit; signed comparisons first flip the sign bit. |
| Narrow unsigned multiplication | Narrow integer-product chiplet, initially 21-bit operands and full 42-bit product; the memory midpoint rewrite handles its 22-bit source factor | Product word and actual operand/result range checks. Local proof auxiliaries, if needed, are explicit committed words. |
| Slice, split, join, fixed shifts, byte windows | Binary-linear word-transform chiplet | Result words, explicit offset/width and exact boundary semantics. This is GF2-linear, generally not F64-linear. |
| Variable shift, rotate, sign extension | Bounded word-transform construction; share its implementation across opcode families | Explicit domain check and result; high EVM shift/index limbs retain their exceptional semantics. |
| Zero test, equality, nonzero | Constrained flag plus inverse/bitwise construction selected by the protocol | The flag is canonical and both implications are checked; a guessed flag is insufficient. |
| BigMul, Keccak | Existing distinguished families | Keep existing word receipts and specialized protocols. |

The transform construction is needed even if the first optimized opcode is ADD: hot-context field extraction, code-byte fetch, mask construction and bounded counter checks all use partial words. Multiplication by a constant field element does not implement integer left shift or bit projection in general.

## Packing that must be reviewed

The [hot-control transport](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/src/programs/evm/control.rs#L9-L98) packs gas32, stack-height11 and paid-memory21 into one word. This encoding is injective only after checking each width. Preserve that ABI if useful, but model projections and repacking with the binary-linear transform relation. Do not infer three independent unconstrained scalar registers from one incoming carrier.

The same rule applies to Rust `pack_input_fields`, paired u32 carriers, selected Boolean flags, sparse Boolean witness columns, EVM's four little-endian 64-bit limbs, and big-endian byte placement inside those EVM words. Bit order and active masks must be explicit. The scalar source guards zero high gas/stack bits today; the new exporter must preserve their meaning as range checks, not erase them because a host type is narrower.

The [existing Rust addition checker](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/src/dsl/mod.rs#L640-L724) already derives carries from the three words. The new protocol should preserve this useful property while reducing the global Boolean/image representation. It should not reintroduce an independent committed carry word per bit.

## Migration order and concrete targets

1. Implement pure word addition and its lowering witness, including 64-bit overflow, four-limb propagation and malformed carry-boundary rejection. Connect ADD, SUB, LT and their common gas/clock/stack guard machinery. Preserve shared pessimistic opcode bodies and witness-dependent dispatch IDs; local chiplet calls do not create new opcode components.
2. Move memory expansion arithmetic to typed narrow-word operations. The [general product](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/ZoltraakEVM/ZkEvm/Circuit/Memory.lean#L71-L103) is exactly 21×22→43 bits; the final cost has 35 bits, even though admitted gas is below 2³². Preserve exact affordability checks and immediate gas subtraction. Do not truncate the cost to 32 bits. Preserve the empty-range rule that arbitrary 256-bit offsets are allowed when length is zero.
3. Migrate bitwise stack operations, code-byte fetch and word-transform helpers. Use one shared transform implementation for MLOAD/MSTORE, byte copies, calldata/code/return-data copies and shift/index helpers. Keep the existing alignment strategy subject to measurement; adding a new opcode component for every local chiplet instruction would defeat batching.
4. Migrate high-impact trie/serialization and frame-management components after the primary word path proves stable. Retain Keccak/BigMul accelerator boundaries throughout. Per-component fallback must retain all original guard and port equations while a family is being migrated.

The retained catalogue reports optimistic ADD/SUB as 37 witness words and 954 Boolean rows, XOR as 33 words and 699 rows, low-index SHL as 65 words and 2,995 rows, low-index SIGNEXTEND as 73 words and 3,505 rows, `memory_grow` as 33 words and 1,967 rows, and `memory_grow_one` as six words and 270 rows. These are [existing catalogue entries](https://github.com/morgana-gpt/zoltraak/blob/4f59bfe1a6ba22a502d95b73983f2361ab924996/IRs/Concrete-costs.csv#L1-L200), not estimates of the new protocol.

## Evidence required for the experiment

Measure committed frame bytes, primary and secondary image bytes, peak resident memory, per-family visits/occupancy, image-map and tiling work, chiplet proving, commitment/opening, and complete proving separately. An addition chiplet reduces Boolean-row/image materialization; it does not automatically imply 64× fewer committed words. The existing backend can already keep some results affine and derive carries.

Use matched pure arithmetic workloads first, then the retained full EVM workloads with identical public statements, gas and storage geometry. Actual complete proofs must verify, and changed sums, overflow bits, range boundaries, transform indices and public bindings must reject. Compare protocol stages under the same allocator, worker count and warm-up conditions; the previous RS64 audit demonstrates why this matters. A kernel-only improvement is not evidence of a complete EVM improvement.

## First operation-preserving exports

The initial working exporter covers the existing optimistic ADD and SUB bodies and the existing general `memory_grow` helper. The new implementation is currently unpublished. Its versioned JSON keeps component names, input/output word positions, zero pins and all resource/call port metadata. Source instruction tags are arithmetic operations rather than fixed chiplet IDs; final lowering into the reviewed chiplet registry remains separate work.

| Exported component | Input words | Source instructions | Output words | Sends / receives |
| --- | ---: | ---: | ---: | ---: |
| ADD optimistic body | 25 | 22 | 22 | 4 / 4 |
| SUB optimistic body | 25 | 22 | 22 | 4 / 4 |
| General memory growth | 10 | 24 | 6, of which 2 returned | 0 / 0 |

Constants and XOR are affine operands. A four-limb ADD/SUB is one source instruction with four explicit result words and no committed per-bit carries. Scalar width checks, comparisons, word slices, code-byte windows and narrow integer products remain visible. The source currently records memory's 21×22 product honestly; the midpoint lowering described in the multiplication-width inventory can map it into a 21×21 engine.

The emitter assigns result slots in linear time, and the witness evaluator rejects forward references, wrong SSA result offsets, oversized input/constants, invalid width parameters and narrow-product operands outside their declared ranges. It also checks component zero pins. This evaluator supplies source witnesses; it is not a proof system or a replacement for proving each chiplet relation.

Light validation compared all three exported ABIs against the current legacy Lean-generated descriptors, including every send/receive/call field and zero-pin array. Full output vectors matched on 84 boundary cases covering gas/stack/clock overflow, code-byte offsets and memory candidates. These finite comparisons are executable evidence only. The source/target equivalence theorem and integration into the experimental proving backend remain required.
