# Canonical word DSL and direct EVM source rewriting

The standalone [Word DSL reference](Word-DSL.md) defines the language, committed component frames, derived chiplet port images and the current resource-integration boundary.

Schema v2 is the source language for the experimental word protocol. Components are authored directly in this language. Its runtime does not recognize old Boolean expressions, choose special lowerings by old component names, or fall back to the schema-v1 importer. The named schema, compiler and initial direct sources are published on the experimental task branch; further family rewrites are incremental.

The Rust entry points are `dsl::word::Source::compile` and `dsl::word::compile_library`. Lean definitions live in `ZkEvm.WordDsl`; direct packed ADD/SUB/AND/OR/XOR source lives in `ZkEvm.WordDsl.PackedArithmetic`, exported by `ExportWordDsl.lean`. The schema-v1 importer and source matcher are historical baseline tools behind the separate `word-chiplets-baseline` feature. The canonical `word-chiplets` feature does not expose them.

## Definitions

A **word** is one 64-bit carrier interpreted in the pinned binary field F64 when used in a field expression. A **named register** identifies a component input or a deterministic instruction result. Declarations include a human-readable role; authors do not need to guess physical offsets.

A **word-affine expression** is a field constant plus named registers multiplied by F64 coefficients. Serialized terms are sorted by register name, have nonzero coefficients and do not repeat registers. XOR is field addition. Integer addition, integer multiplication and shifts are explicit operations with different semantics.

An **instruction** computes named result words and introduces its intrinsic chiplet constraints. Each source result occupies a primary word carrier. The compiler may additionally allocate an unnamed implementation carry for discarded modular carry; it is excluded from the source trace and source expressions. An **assertion** adds a supported constraint without allocating another result. A width is enforced by an operation or assertion; a name or role description is not a trusted range assumption.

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
| `mask64` | Low-prefix or left-retained mask with amount < 64; one Mask64 invocation. |
| `slice` | Fixed extraction; one And64 check with a field-scaled result image. |
| `fixedShift` | Fixed truncated left/right shift; one And64 check or a zero check. |
| `shift64` | Bounded variable shift with three explicit results; lowers to Mask64 + And64 + FieldMul64. |
| `codeByte` | Select one of 32 bytes from four code words; a shared Boolean GKR family checks index/result ranges. |

Assertions support AND, field multiplication, range and equality. There is no unrestricted host-predicate operation. The witness evaluator reports admission failures; it is not a cryptographic verifier.

Fixed slices do not claim that arbitrary bit projection is F64-linear. For r = slice(a,k,w), the local check is And64(a, windowMask, Xᵏr). Multiplication by nonzero Xᵏ is injective, and the actual masked word has the required unreduced quotient. Fixed left shifts use X⁻ᵏ on the result. These are genuine local AND checks with word-affine images.

## Direct packed binary stack operations

The source declares 22 input carriers: run, frame, code, clock, PC, packed hot context, code size, four code limbs, eight stack-value limbs and three previous timestamps. The hot carrier contains remaining gas (32 bits), stack height (11 bits) and paid memory extent (21 bits). The source uses the existing nine-word control tuple directly.

The common instructions are checked clock/PC increments, a packed hot subtraction, a height slice, a checked index subtraction, the low-PC slice, CodeByte and three checked timestamp subtractions. Assertions check the hot subtraction's gas/height carry taps and the successor height range. ADD/SUB prepend a four-limb integer operation. AND/OR prepend four limb-wise conjunctions. XOR is an affine output expression and prepends no instruction. For OR, the conjunction result is reused in a XOR b XOR (a AND b); no separate OR output carrier is allocated. All five operations use one source constructor with the same gas-three charge and resource/control handling.

| Source | Primary words | AddCarry64 invocations | And64 invocations | CodeByte invocations | Raw image words |
| --- | ---: | ---: | ---: | ---: | ---: |
| ADD / SUB | 37 | 11 | 4 | 1 | 73 |
| AND / OR | 36 | 7 | 8 | 1 | 65 |
| XOR | 32 | 7 | 4 | 1 | 53 |

The image counts use the selected single addition primitive and remain pending backend integration validation. ADD/SUB retain 36 named source words plus one compiler-owned internal carry; AND/OR/XOR primary counts are unchanged. These layouts are authored directly. No legacy matcher or rewrite from an imported Boolean program is involved. Resource sends use the same affine result expressions as the named component outputs; no later adapter reconstructs them.

CodeByte takes `[code_word_0, code_word_1, code_word_2, code_word_3, byte_index, result]`. Packed arithmetic supplies byte_index = 31 XOR low_PC. The five-stage byte-selection tree has 248 products. Intermediate mux wires stay in local chiplet workspace rather than the global witness.

`IRs/Experimental-packed-arithmetic.md` records the packed arithmetic construction and its earlier baseline layout. Canonical authoring is now the direct schema-v2 source above. The current scope is executable correctness checks, protocol integration and measurements. Formal equivalence obligations may be recorded, but proving them is outside this pass.

## Direct memory expansion

The nonempty growing-range source is `ZkEvm.WordDsl.Memory.grow`. Its 10 inputs are remaining gas, old paid extent, four offset limbs and four count limbs. It returns remaining gas and the new paid extent. Empty ranges and ranges inside the paid extent retain separate paths; this source does not constrain the arbitrary offset allowed on an empty-range path.

The source computes required extent as the complete `(offset + count + 31) >> 5`, then uses Narrow21 on that extent. This checks the high bits rather than discarding them. It uses two exact squares and computes C(w) = 3w + floor(w²/512) for each extent. It subtracts C(new) − C(old) from gas only after retaining the full cost. The source checks nonempty count, strict growth, input ranges and affordability.

With the current fixed chiplet collection, the alternative difference-product route needs one 21×21 product for the 21×22 wrapper and another Narrow21 invocation for the old nine-bit square, in addition to selection/split plumbing. The direct two-square construction uses the same number of actual multiplication-family invocations and has simpler data flow. Its provisional inventory is 25 primary words, 10 AddCarry, 12 AND and two Narrow21 invocations, with 92 raw image words under the selected single addition primitive; new backend execution and proof timing remain to be checked.

## Rewriting further families

1. Rewrite scalar bookkeeping and common arithmetic with named operations. Preserve shared rare-case bodies and resource/control interfaces; local chiplet calls do not require new opcode component IDs.
2. Rewrite memory charging explicitly with NarrowMul21, slices, field selection and addition. Keep complete cost bits until affordability is decided and subtract remaining gas immediately. Empty ranges retain arbitrary offsets.
3. Rewrite copies, variable shifts and serialization with shared local Boolean families and fixed masks/slices. Measure alternatives rather than assuming a word-stage barrel network is efficient.
4. Rewrite resource/frame and storage families while retaining Keccak and BigMul as distinguished accelerators. External calls remain explicit and resolve through a supplied callee directory.

Actual scalar multiplication widths are recorded in `IRs/Experimental-word-multiplication-widths.md`. Wider integer helper ABIs do not force every scalar multiply to use a wider engine.

## Binding, validation and measurements

The selected backend has seven batch tags in six families: FieldMul, AND, one Add primitive, Narrow21, two mask forms and CodeByte. Add always links outgoing carry and checks a compiler-derived initial residual. Modular final carries use unnamed implementation words, not extra source results. Variable shifts use mask/AND/field multiplication and the dedicated shifter is baseline-only. This replacement is pending backend integration; older published diagnostics retain their original nine-mode/17-tag or four-form/10-tag provenance.

The default `Compiled::images()` binds semantic signatures to the fixed builtin protocol registry, including public addition modes. An explicitly named `images_with_backend` hook is separate. Ordinary callers cannot accidentally substitute a same-arity chiplet through a required numeric-ID callback.

The compiler rejects duplicate/forward names, malformed result arities, noncanonical affine expressions, invalid parameters, unknown JSON fields and unresolved/mismatched library calls. A compiled component retains immutable source, named layout and public signatures. Program authentication must include carry modes, geometry and source parameters.

Compiler/native checks are diagnostics; complete prover/verifier runs establish executable protocol acceptance. Compare frame words, image words, local workspace, proving stages, proof bytes and total time separately under matched allocator, worker and warm-up settings. A smaller frame alone does not establish a full EVM speedup.
