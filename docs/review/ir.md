# Reference · component IR and handle allocation

A component carries two descriptions of the same values. **Execution** records how to compute a value. **Constraints** describe where it appears in witness storage and in the images. The join key is an AffineUN handle with a component owner, an ID and a bit width.

## Trace one multiplication through both representations

Take two private inputs x and y, bind both to witness storage, apply an affine helper h to x, then compute z = h(x) · y with an inferred result. The IDs below assume these are the only operations. Locations W₀…W₂ are symbolic allocations.

```text
       operation                 execution ID          matrix expression
  1    private inputs            0 = x, 1 = y          None, None
  2    to_wtns(x), to_wtns(y)    0, 1 unchanged        W₀, W₁
  3    h(x)                      2 = app 0, out 0      Application(0,0)
  4    product(h(x),y)           3 = Product(2,1)      W₂
                                    │                    │
              ┌─────────────────────┘                    └─────────────┐
              ▼                                                        ▼
       execution.dependencies                          family.rows[row]
       0 ← ∅       1 ← ∅                               A ← id 2 = h(W₀)
       2 ← {0}     3 ← {2,1}                           B ← id 1 = W₁
              │                                        C ← id 3 = W₂
              ▼                                                        │
       writer computes z ─────────── stores W₂ ────────────────────────┘
```

| Step | IR mutation | Consequence |
|---|---|---|
| 1 | [private](../../src/dsl/build/mod.rs#L274 "Builder::private") appends None to exprs. | A private value already has an execution ID. It has no matrix formula yet. |
| 2 | [to_wtns](../../src/dsl/build/mod.rs#L289 "Builder::to_wtns") calls [allocate_source](../../src/dsl/build/mod.rs#L334 "Builder::allocate_source") once for a private ID. | The existing entry becomes a full-width witness term. Rebinding this handle leaves the allocation unchanged. |
| 3 | [application](../../src/dsl/build/mod.rs#L390 "Builder::application") deduplicates definitions by Arc identity and calls by definition and arguments. | An [Application source](../../src/dsl/build/mod.rs#L142 "Source") addresses the application and output number. The application stores the argument handles. Repeating h(x) can reuse ID 2. |
| 4 | [product](../../src/dsl/build/mod.rs#L434 "Builder::product") allocates a witness and adds a Product only for an inferred result. | Providing an existing result still adds an A/B/C row with a shared offset. It creates no product producer. |

The important distinction is visible at ID 3. Execution needs two operands to compute z. Matrix lowering reads W₂ directly. The relation between them lives in the gate row. Following the witness term recursively as an execution dependency would lead back to ID 3.

## Which pass owns which data

```text
  constructor calls
       │
       ▼
  BuiltComponent ─────────────────────────────────────────────────────┐
  │  ComponentIr                                                      │
  │    exprs[id]  = None or {bits, constant, terms[]}                 │
  │    terms      = (Witness | Application, src_off, dst_off, len)    │
  │    defs[] ← applications[] ← expression sources                   │
  │    inputs, witnesses, products, advice, loop_end, outputs          │
  │  physical data                                                    │
  │    witness layout, Boolean/field families, left/right tuples       │
  └───────────────────────────────────────────────────────────────────┘
       │ collect components in canonical ID order
       ▼
  BuiltProgram = root + dispatch[] + paths[] + symbols[] + components[] in canonical ID order
       │
       ├─ definitions → native probes → install extracted affine terms
       │                                      │
       │                   layouts + formulas ┴→ W-to-image maps → key
       │
       └─ finalized IR → cached ExecutionPlan
                             ├─ effects + returns → WG1 tasklets or calls
                             └─ physical stores   → WG2 writer
```

These branches show dependencies. The [code generation driver](../../xtask/src/codegen.rs#L130 "codegen+54") installs extraction before emitting WG1 and the matrix modules, then emits WG2. A component's execution plan is built lazily and shared.

| Pass | Reads → writes | What survives |
|---|---|---|
| Construct | [BuildPass::run](../../src/dsl/build/program.rs#L115 "BuildPass::run") → [ComponentIr and layouts](../../src/dsl/build/mod.rs#L166 "ComponentIr") | The builder's application cache is temporary. The component keeps definitions, applications and terms. |
| Link | [Registry](../../src/dsl/registry.rs#L593 "Target::build") → [BuiltProgram](../../src/dsl/build/program.rs#L213 "BuiltProgram") | The constructors share an affine definition cache. Linking unzips the ordered entries. |
| Extract | [Unique binary definitions](../../src/dsl/build/kernels.rs#L8 "BuiltProgram::binary_definitions") → [probe](../../src/dsl/build/affine.rs#L242 "probe") → [install](../../src/dsl/build/kernels.rs#L21 "BuiltProgram::install_extraction") | h(0) gives the constant. h(eᵢ) XOR h(0) gives column i. Adjacent diagonal runs become terms over formal arguments. Installation fills each definition once. The application IDs stay intact. |
| Lower images | [Component maps](../../src/dsl/build/vspark/lower.rs#L359 "component") → [dictionary and component maps](../../src/dsl/build/vspark/mod.rs#L101 "BuiltProgram::lower") | The physical offsets determine map coordinates. Recursive lowering inlines single-use entries and compares against sparse images. |
| Plan execution | [ExecutionPlan::build](../../src/dsl/build/execution.rs#L34 "ExecutionPlan::build") → [cached plan](../../src/dsl/build/execution.rs#L28 "ComponentIr::execution") | Producer and dependency arrays are indexed by execution ID. Inputs, recorded advice and returns have separate word offsets. |

## How the same IR produces two different programs

```text
  producer[id]        dependencies[id]          WG2 source
  Local               ∅                         WG1 only
  Input               ∅                         input words at offset
  Stateful            ∅                         recorded advice lane
  Pure                site arguments            recompute pure site
  Product             two operands              recompute product
  Affine              term sources / app args   evaluate expression
           │
           ├─ WG1           ordered effects → decision → selected path
           │                 shared slots → selected record
           │
           └─ WG2 backward   destination word → pieces → required IDs
              WG2 forward    emit producers → combine pieces → word store
```

[Dependency construction](../../src/dsl/build/execution.rs#L65 "ExecutionPlan::build+31") requires each dependency ID to precede its user. Stateful values are leaves for replay. The [WG1 visitor](wg1.md) executes stateful sites in order and saves live results.

[WG2 output planning](../../src/dsl/build/wg2.rs#L236 "outputs") starts from witness and image destinations. [The writer](../../src/dsl/build/wg2.rs#L311 "emit_writer") checks coverage, sorts stores by each word's largest contributing ID and requires only reachable producers. The custom Keccak frame uses its own output layout.
