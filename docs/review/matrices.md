# V-SPARK and key construction

Start from a BuiltProgram with extraction installed. The compiler and key builder can run in different processes. Each constructs its own maps. The two timelines share a representation, with no required ordering between them.

## Construct a reusable key

```mermaid
sequenceDiagram
    participant C as Caller
    participant B as BuiltProgram
    participant M as Maps
    participant V as VsparkMatrix
    participant K as Verifier
    C->>B: 1. Borrow the extracted program
    B->>M: 2. Lower components into one dictionary
    M->>M: 3. Check images and collect sizes
    M->>V: 4. Borrow map windows
    V->>V: 5. Build owned evaluation plans
    V->>K: 6. Move matrix into the verifier
    K-->>C: 7. Expose a borrowed matrix
```

| Step | Source | Lifetime and handoff |
|---|---|---|
| 1 | [Verifier::vspark](../../src/verifier/mod.rs#L103 "Verifier::vspark") | The caller supplies a profile. The constructor borrows the build for this call. |
| 2 | [lower](../../src/dsl/build/vspark/mod.rs#L101 "BuiltProgram::lower") · [ProgramMatrices](../../src/dsl/build/vspark/mod.rs#L22 "ProgramMatrices") | Component maps reference entries by ID. Recursive lowering inlines single-use entries before checking the images. |
| 3 | [lower_key](../../src/dsl/build/sparse.rs#L89 "BuiltProgram::lower_key") · [sparse_images](../../src/dsl/build/vspark/mod.rs#L124 "BuiltProgram::sparse_images") | During lowering the callback counts live bits and emits sparse entries in prover builds. The validated program, maps and sizes return together. |
| 4 | [VsparkMatrix::new](../../src/verifier/vspark.rs#L120 "VsparkMatrix::new") · [windows](../../src/verifier/vspark.rs#L76 "windows") | The optional Keccak port is installed first. Windows borrow maps and translate packed tuples to tensor slots. |
| 5 | [matrix fields](../../src/verifier/vspark.rs#L32 "VsparkMatrix") · [construction](../../src/verifier/vspark.rs#L154 "VsparkMatrix::compile") | Point and fresh plans survive construction. Prover builds also keep products and both directional plans. The local windows and maps expire here. |
| 6 | [Verifier::new](../../src/verifier/mod.rs#L83 "Verifier::new") | The verifier owns the boxed matrix and program ID. The caller can drop the build and reuse the key across batches. |
| 7 | [matrix](../../src/verifier/mod.rs#L120 "Verifier::matrix") · [evaluation methods](../../src/verifier/vspark.rs#L202 "VsparkMatrix::eval_fresh") | Each access borrows from the verifier. The alternative [naive constructor](../../src/verifier/mod.rs#L99 "Verifier::naive") takes an owned sparse program. |

## Compare generated declarations with actual images

```mermaid
sequenceDiagram
    participant B as Compiler
    participant S as Static maps
    participant T as Test
    participant W as WG2 output
    B->>S: 8. Emit declarations into WG1
    S->>T: 9. Load a fresh dictionary
    T->>W: 10. Generate a trace and write images
    T->>T: 11. Compare coefficients for every component
    W-->>T: 12. Compare each live instance
```

| Step | Source | Lifetime and handoff |
|---|---|---|
| 8 | [emit_vspark_crates](../../src/dsl/build/vspark/export.rs#L189 "BuiltProgram::emit_vspark_crates") · [write module](../../xtask/src/codegen.rs#L137 "codegen+57") | Generated Rust survives the compiler process. |
| 9 | [StaticProgram::load](../../src/dsl/build/vspark/export.rs#L91 "StaticProgram::load") · [test setup](../../examples/common/vspark.rs#L55 "all_images_match_sparse_and_generated_writers") | The test owns reconstructed maps alongside flat, scoped and sparse references. |
| 10 | [generate and write](../../examples/common/vspark.rs#L66 "all_images_match_sparse_and_generated_writers+11") | Records feed allocation. The result owns the buffers used below. |
| 11 | [expand and compare](../../examples/common/vspark.rs#L118 "all_images_match_sparse_and_generated_writers+63") · [coordinates](../../examples/common/vspark.rs#L8 "coordinates") | Expanded columns are temporary per image. This loop also covers components with zero instances. |
| 12 | [compare image slices](../../examples/common/vspark.rs#L146 "all_images_match_sparse_and_generated_writers+91") | For each recorded instance the test borrows witness words and checks three evaluations against the writer output. |
