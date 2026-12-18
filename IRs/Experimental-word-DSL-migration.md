# Canonical word DSL and direct EVM source rewriting

Schema v2 is the source language for the experimental word protocol. Components are authored directly in this language. Its runtime does not recognize old Boolean expressions, choose special lowerings by old component names, or fall back to the schema-v1 importer. The new schema, compiler and direct Lean source are unpublished until task-branch integration.

The Rust entry points are `dsl::word::Source::compile` and `dsl::word::compile_library`. Lean definitions live in `ZkEvm.WordDsl`; direct packed ADD/SUB source lives in `ZkEvm.WordDsl.PackedArithmetic`, exported by `ExportWordDsl.lean`. The schema-v1 importer and source matcher are historical baseline tools behind the separate `word-chiplets-baseline` feature. The canonical `word-chiplets` feature does not expose them.

## Definitions

A **word** is one 64-bit carrier interpreted in the pinned binary field F64 when used in a field expression. A **named register** identifies a component input or a deterministic instruction result. Declarations include a human-readable role; authors do not need to guess physical offsets.

A **word-affine expression** is a field constant plus named registers multiplied by F64 coefficients. Serialized terms are sorted by register name, have nonzero coefficients and do not repeat registers. XOR is field addition. Integer addition, integer multiplication and shifts are explicit operations with different semantics.

An **instruction** computes named result words and introduces its intrinsic chiplet constraints. Each result occupies a primary word carrier. An **assertion** adds a supported constraint without allocating another result. A width is enforced by an operation or assertion; a name or role description is not a trusted range assumption.

A **component** contains named inputs, instructions, assertions, named output expressions, resource sends/receives, callee observations and return expressions. Resource and call arguments are word-affine expressions. Local instructions do not create execution calls or opcode component IDs: their images go to shared chiplets through the public secondary layout.

## Operations

| Operation | Semantics and target |
| --- | --- |
| `fieldMul` | F64 multiplication; one FieldMul64 invocation. |
| `and64` | Bitwise conjunction; one And64 invocation. |
| `add64` | Addition modulo 2⁶⁴, optionally requiring a public final carry; one AddCarry64 invocation. |
| `sub64` | Subtraction modulo 2⁶⁴, optionally requiring a public borrow; complement plus initial carry one. |
| `addChain` | Modular multi-limb ADD/SUB; one AddCarry64 invocation per limb and no independent carry-vector witness. |
| `narrowMul21` | Exact unsigned 21×21→42 integer product, including operand range checks. |
| `slice` | Fixed extraction; one And64 check with a field-scaled result image. |
| `fixedShift` | Fixed truncated left/right shift; one And64 check or a zero check. |
| `shift64` | Bounded variable shift; the shared local Boolean GKR family checks amount < 64. |
| `codeByte` | Select one of 32 bytes from four code words; a shared Boolean GKR family checks index/result ranges. |

Assertions support AND, field multiplication, range and equality. There is no unrestricted host-predicate operation. The witness evaluator reports admission failures; it is not a cryptographic verifier.

Fixed slices do not claim that arbitrary bit projection is F64-linear. For r = slice(a,k,w), the local check is And64(a, windowMask, Xᵏr). Multiplication by nonzero Xᵏ is injective, and the actual masked word has the required unreduced quotient. Fixed left shifts use X⁻ᵏ on the result. These are genuine local AND checks with word-affine images.

## Direct packed ADD/SUB

The source declares 22 input carriers: run, frame, code, clock, PC, packed hot context, code size, four code limbs, eight stack-value limbs and three previous timestamps. The hot carrier contains gas32, height11 and paid-memory21. The source uses the existing nine-word control tuple directly.

Instructions are the four-limb arithmetic operation, checked clock/PC increments, a packed hot subtraction, a height slice, a checked index subtraction, the low-PC slice, CodeByte and three checked timestamp subtractions. Assertions check the hot subtraction's gas/height carry taps and the successor height range. These declarations produce the 36-word layout directly. No legacy matcher or rewrite from a 59-word imported program is involved.

CodeByte takes `[code_word_0, code_word_1, code_word_2, code_word_3, byte_index, result]`. Packed arithmetic supplies byte_index = 31 XOR low_PC. The five-stage byte-selection tree has 248 products. Intermediate mux wires stay in local chiplet workspace rather than the global witness.

`IRs/Experimental-packed-arithmetic.md` records the packed arithmetic construction and its earlier baseline layout. Canonical authoring is now the direct schema-v2 source above. The current scope is executable correctness checks, protocol integration and measurements. Formal equivalence obligations may be recorded, but proving them is outside this pass.

## Rewriting further families

1. Rewrite scalar bookkeeping and common arithmetic with named operations. Preserve shared rare-case bodies and resource/control interfaces; local chiplet calls do not require new opcode component IDs.
2. Rewrite memory charging explicitly with NarrowMul21, slices, field selection and addition. Keep complete cost bits until affordability is decided and subtract remaining gas immediately. Empty ranges retain arbitrary offsets.
3. Rewrite copies, variable shifts and serialization with shared local Boolean families and fixed masks/slices. Measure alternatives rather than assuming a word-stage barrel network is efficient.
4. Rewrite resource/frame and storage families while retaining Keccak and BigMul as distinguished accelerators. External calls remain explicit and resolve through a supplied callee directory.

Actual scalar multiplication widths are recorded in `IRs/Experimental-word-multiplication-widths.md`. Wider integer helper ABIs do not force every scalar multiply to use a wider engine.

## Binding, validation and measurements

The default `Compiled::images()` binds semantic signatures to the fixed builtin protocol registry, including public addition modes. An explicitly named `images_with_backend` hook is separate. Ordinary callers cannot accidentally substitute a same-arity chiplet through a required numeric-ID callback.

The compiler rejects duplicate/forward names, malformed result arities, noncanonical affine expressions, invalid parameters, unknown JSON fields and unresolved/mismatched library calls. A compiled component retains immutable source, named layout and public signatures. Program authentication must include carry modes, geometry and source parameters.

Compiler/native checks are diagnostics; complete prover/verifier runs establish executable protocol acceptance. Compare frame words, image words, local workspace, proving stages, proof bytes and total time separately under matched allocator, worker and warm-up settings. A smaller frame alone does not establish a full EVM speedup.
