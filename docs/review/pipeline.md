# From DSL source to a witness generator

A program author writes Rust functions that describe components. **Build** runs those functions with symbolic handles and produces an intermediate representation (IR) called `BuiltProgram`. **Witness generator compilation (WGC)** turns that description into reusable Rust code. The generated code later runs on concrete inputs.

```text
DSL → Build → BuiltProgram → WGC → generated Rust
```

**What gets generated?** WG1 runs the program, returns its results and records the inputs and stateful results for each component instance. WG2 reads those records and writes the witness W and its images. W stores the values used by the constraints. An image stores the values supplied to a gate or permutation tuple. The affine kernel crate supplies computations shared by the generators.

## Build inputs

| DSL declaration | Meaning during Build | Effect on generated code |
|---|---|---|
| [Program::Config](../../src/dsl/build/program.rs#L178 "Program") | Selects the configuration type. [Config](../../src/dsl/build/mod.rs#L61 "Config") specifies Metadata, communication WORD_BITS, registry COMPONENT_ID_BITS and FIELD_BITS. | The [driver](../../xtask/src/codegen.rs#L131 "codegen+57") passes P::Config to WG1, which emits metadata initializers and checks word and ID widths. Field encoding is fixed at 128 bits. |
| [Program::State and Inputs](../../src/dsl/build/program.rs#L180 "Program::State") | State is the application context. Inputs is the root input representation in little-endian u64 limbs. | The generated entry accepts state and input words. Program::inputs supplies a fresh execution. init_root prepares entry resources. allocation_hints estimates record capacity. |
| [Component signature](../../src/dsl/build/program.rs#L113 "BuildPass::run") | Width lists declare authenticated inputs followed by executor-only inputs. For wtns_inputs, [accept](../../src/dsl/build/program.rs#L38 "CallConvention::accept") builds the identity constraints before the body. The receipt uses the accepted ID and authenticated results. | Input order determines word offsets. Only authenticated inputs are automatically allocated in W. |
| [Component body](../../src/dsl/build/program.rs#L93 "BuildPass::run_called") | Builder calls introduce values, computations, constraints and returns. | WG1 needs effects and return values. WG2 needs the computations that supply physical stores. |
| [Program::build](../../src/dsl/build/program.rs#L199 "Program::build") | The chosen registry supplies an entry component and an ordered set of constructors. | The linked program fixes dispatch order and the default root. |

## Build lowering

| Input | Transformation | Result in the IR |
|---|---|---|
| Declared widths | [Allocate handles](../../src/dsl/build/program.rs#L121 "BuildPass::run+8"), materialize authenticated inputs and [bind registry IDs](../../src/dsl/registry.rs#L497 "bind_ids"). | inputs and exprs with one index per value. An executor-only input starts with no formula. |
| Private value | [to_wtns](../../src/dsl/build/mod.rs#L279 "Builder::to_wtns") assigns a witness location if needed. | Same handle, an identity formula over W, and a witnesses entry. |
| Affine helper and arguments | [Intern the signature and reuse identical applications](../../src/dsl/build/mod.rs#L380 "Builder::application"). | defs describes operations. applications binds arguments. An expression selects a result lane. |
| Advice callback | [Check widths and allocate result handles](../../src/dsl/build/advice.rs#L44 "Builder::advise"). | A Site with arguments, results and calling convention. Stateful results are saved during WG1. |
| Multiplication or assertion | [Choose the family and assign A, B, C](../../src/dsl/build/mod.rs#L424 "Builder::product"). | One row block. Only an inferred result also gets a Product and a new witness. |
| Tuple or call | [Append ordered lanes](../../src/dsl/build/matrix.rs#L13 "Builder::port") and [encode authenticated results](../../src/dsl/build/program.rs#L45 "CallConvention::call_tuple"). | Left and right streams retain tuple boundaries. Authenticated results come before executor-only outputs. |
| Helper scopes and unfinished allocations | [Group related allocations](../../src/dsl/build/layout.rs#L328 "Builder::allocation_group_with") and [finish layouts](../../src/dsl/build/mod.rs#L467 "Builder::finish"). | Stable locations resolve to physical bit offsets. Permutation lanes retain declaration order. |
| Completed components | [Build once in canonical ID order](../../src/dsl/registry.rs#L517 "Target::build") and link the symbols and bodies. | [BuiltProgram](../../src/dsl/build/program.rs#L205 "BuiltProgram") owns the final component list. Builder caches stay behind. |

## Dispatch IDs and acceptance

The [registry](../../src/dsl/registry.rs#L436 "Target::resolve") merges all introductions of the same component into one set of ID ranges. In the [opcode example](../../tests/dispatch.rs#L13 "Opcodes::accept"), the IDs 8 through 11 share one component. Build calls `b.accept(args)` once. The convention uses the first authenticated argument as the ID and emits the Boolean constraint `opcode & !3 == 8`. The [body](../../tests/dispatch.rs#L27 "operation") returns that expression. The [receipt](../../src/dsl/build/program.rs#L93 "BuildPass::run_called") uses it as the target.

With opcode 10, both sides encode `[10, 10, 10, 1]` as argument, result, ID and terminator. [WG1 dispatch](../../src/dsl/build/wg1.rs#L663 "BuiltProgram::emit_dispatch") maps 10 to dense index 1. One component record selects the same WG2 writer and matrices for all four opcodes.

## The exact boundary between Build and WGC

`BuiltProgram.components[i]` describes a component **type**. `component.ir` holds its computations. The same component also owns `witness`, `boolean`, `field` and `permutation` layouts. At this boundary the binary helper signatures are known, the extracted formulas are still empty, and the execution plan is uninitialized. See the [IR field guide](fields.md) for the complete listing.

## WGC lowering

| Input from Build | Transformation | Result |
|---|---|---|
| Binary definitions | [Specialize and compile native wrappers](kernels.md). Probe zero and single-bit inputs, merge diagonal runs and validate the extracted operations. | Native kernel crate and extracted formulas installed in BinaryDefinition.extracted. |
| Inputs, products, expressions, advice and returns | [Build the cached ExecutionPlan](../../src/dsl/build/execution.rs#L32 "ExecutionPlan::build"). Assign one producer per value, replay dependencies and word offsets. | A shared plan for both emitters. It has no per-instance values. |
| Plan, effects and outputs | [Compile WG1](wg1.md). Derive prerequisite sets, tasklets and wakes, or emit direct visitors for synchronous calls and loops. | WG1 Rust functions and record format. Matrix declarations are published with this crate. |
| Plan, witness locations and image targets | [Compile WG2](wg2.md). Invert physical locations into destination words, check coverage and emit reachable producers in store order. | Per-component Rust writers and static strides, tuple widths and record sizes. |
| Installed formulas and physical layouts | [Export formula tables](../../src/dsl/build/export.rs#L6 "BuiltProgram::emit_matrices") and [compose V-SPARK maps](../../src/dsl/build/vspark/lower.rs#L338 "map_images"). | Two static representations of the same W-to-image relations. |

For a concrete trace, [follow one 64-bit addition](lowering.md) from its Rust source to the values each generator computes.
