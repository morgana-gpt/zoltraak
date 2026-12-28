# Appendix · compiler driver and crate installation

One invocation of `cargo xtask codegen <name>` turns registered Rust components into three reusable crates. The compiler runs the component constructors before it has any execution inputs. The [component macro](../../dsl-macros/src/lib.rs#L106 "component") supplies the [constructor adapter](../../dsl-macros/src/lib.rs#L153 "component+47") at Rust compile time.

```mermaid
sequenceDiagram
    participant X as WGC driver
    participant R as Registry
    participant B as Builder
    participant P as BuiltProgram
    participant C as Cargo
    participant F as Installed crates
    X->>R: 1. Build selected target
    R->>B: 2. Replay each constructor in canonical ID order
    B->>R: 3. Return the component IR and layouts
    R->>P: 4. Link components and transfer to driver
    X->>C: 5. Compile and run candidate kernels
    C->>P: 6. Install extracted terms via driver
    P->>C: 7. Emit and compile WG1 with matrices
    P->>C: 8. Emit and compile WG2
    X->>F: 9. Install all three crates
```

## Source map

| Step | Definition and handoff |
| --- | --- |
| 1 | [xtask](../../xtask/src/main.rs#L12 "programs") discovers example manifests. [Cargo](../../xtask/src/main.rs#L158 "run") builds the [driver](../../xtask/src/codegen.rs#L74 "main+6") with the selected program. The driver calls [Program::build](../../src/dsl/build/program.rs#L207 "Program::build"). Each implementation picks a registry, root and configuration, as in [RAM](../../examples/ram/program/src/lib.rs#L112 "Target::build"). |
| 2 | The registry [resolves IDs](../../src/dsl/registry.rs#L452 "Target::resolve"), [specializes constructors](../../src/dsl/registry.rs#L498 "Target::specialize") and [builds each path once](../../src/dsl/registry.rs#L593 "Target::build"). [BuildPass::run](../../src/dsl/build/program.rs#L115 "BuildPass::run") borrows the configuration and temporarily swaps in the shared affine cache. |
| 3 | [Builder::finish](../../src/dsl/build/mod.rs#L477 "Builder::finish") consumes the builder and finalizes the witness, Boolean, field and permutation layouts. |
| 4 | [BuiltProgram::link_paths](../../src/dsl/build/dag.rs#L106 "BuiltProgram::link_paths") owns ID ranges, symbols and components in dense index order. [codegen](../../xtask/src/codegen.rs#L77 "codegen") takes ownership of the result. |
| 5 | [emit_kernels](../../src/dsl/build/kernels.rs#L37 "BuiltProgram::emit_kernels") generates specialized native functions and extraction code. [driver](../../xtask/src/codegen.rs#L108 "codegen+31") runs the [wgc binary](../../xtask/src/codegen.rs#L28 "WGC") in a child process. |
| 6 | [Driver reads terms.json](../../xtask/src/codegen.rs#L120 "codegen+43"). [install_extraction](../../src/dsl/build/kernels.rs#L21 "BuiltProgram::install_extraction") checks definition counts and output widths, then sets each binary definition's extracted terms once. |
| 7 | [WG1](../../src/dsl/build/wg1.rs#L7 "BuiltProgram::emit_wg1"), [matrices](../../src/dsl/build/export.rs#L6 "BuiltProgram::emit_matrices") and [vSpark declarations](../../src/dsl/build/vspark/export.rs#L183 "BuiltProgram::emit_vspark") share a [staged crate](../../xtask/src/codegen.rs#L121 "codegen+44"). Its [build script](../../xtask/src/codegen.rs#L56 "CHECK_MATRICES") compares fresh extraction with the saved terms. |
| 8 | [WG2](../../src/dsl/build/wg2.rs#L8 "BuiltProgram::emit_wg2") becomes a [separate crate](../../xtask/src/codegen.rs#L143 "codegen+66") built against the same candidate kernels. Both generators use the [execution plan cached on the component IR](../../src/dsl/build/execution.rs#L28 "ComponentIr::execution") for record offsets. |
| 9 | [Publication](../../xtask/src/codegen.rs#L155 "codegen+78") begins after both builds succeed. [install](../../xtask/src/codegen.rs#L196 "install") skips identical files and renames changed files individually. |

## Lifetime boundaries

- **One constructor call.** The builder owns temporary handles. Its [finished component](../../src/dsl/build/mod.rs#L191 "BuiltComponent") retains the intermediate representation (IR) and layouts. The affine cache is shared across component constructors. The [registry scope](../../src/dsl/registry.rs#L32 "RegistryScope::drop") restores the previous thread-local context when target construction ends.
- **One code generation run.** The linked program stays in the driver process through both generator builds. The child returns terms through a file. The [launcher](../../xtask/src/main.rs#L131 "stage") gives each stage a fresh temporary directory with its checked-in dependency versions. Cargo checks the lock before running the stage. The launcher removes the directories when the driver exits.
- **Later executions.** The installed affine kernels, WG1 and WG2 sources under `.local/` outlive the compiler. [WG1](../../src/dsl/build/sequential.rs#L189 "BuiltProgram::direct_wg1") produces instance records that [WG2 allocation](../../src/dsl/build/wg2.rs#L92 "ENTRY+12") borrows. The generated matrix modules are available independently of those records.
