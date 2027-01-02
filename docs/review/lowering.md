# Worked example · adding two 64-bit words

[add_word](../../examples/arithmetic/program/src/lib.rs#L5 "add_word") computes **x + y + cin**. The first two arguments are unsigned 64-bit words. The third is a single incoming carry bit. The function returns the low 64 bits of the sum and a one-bit carry out. For example, adding 1 to the largest 64-bit word with cin = 0 gives sum = 0 and carry out = 1.

## What the author writes

```rust
#[component(unconstr_inputs = [64,64,1])]
pub fn add_word(b: &mut Builder) {
    let [x, y, cin] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (sum, carry) = carrying_add(b, x, y, cin);
    b.unconstr_return([sum, carry]);
}
```

The component takes a **Builder** because it runs during Build. The attribute declares the widths of the three runtime arguments. The first line in the body gives each argument a witness slot. [carrying_add](../../src/dsl/build/helpers/mod.rs#L104 "carrying_add") constructs the computation and its constraints. The last line declares the two executor outputs.

## What Build records

A 64-bit addition has an outgoing carry at every bit position. [carries](../../src/dsl/build/helpers/mod.rs#L45 "carries") packs all 64 outgoing carries into one word. Shift that word left by one and insert cin at bit zero to get the incoming carry at each position. [carry_terms](../../src/dsl/build/helpers/mod.rs#L66 "carry_terms") computes this word, the sum and the final carry. [assert_majority](../../src/dsl/build/helpers/mod.rs#L34 "assert_majority") constrains each outgoing carry to equal the majority of the two input bits and their incoming carry.

| Value IDs | Build operation | Meaning and consumer |
|---|---|---|
| v0, v1, v2 | Allocate x, y and cin. | Inputs to WG1 and WG2. The same IDs acquire witness formulas. |
| v3…v18 | [Bind one constant per registry entry](../../src/dsl/registry.rs#L513 "bind_ids"). | The [arithmetic registry](../../examples/arithmetic/program/src/lib.rs#L130 "component_registry") has 16 entries. These constants are absent from the reachable addition graph below. |
| v19 | Pure advice computes outgoing carries. | Both generators recompute it. WG2 also writes it into W. |
| v20, v21, v22 | One three-result affine application. | v20 is the incoming carry word used by the gate. WG1 returns v21 as the sum and v22 as carry out. |
| v23, v24, v25 | XOR x, y and outgoing respectively with v20. | WG2 writes these as A, B and C. A AND B = C checks all 64 carry positions together. |

## Which values each generator needs

Read the graph from the inputs down. The purple branch supplies the Boolean constraint. The orange branch supplies the caller’s results and the record that WG2 reads. Each v-number is an index in ComponentIr.exprs. The diagram shows dependencies across the two generated functions. Each function evaluates its own copy of shared computations.

```text
  ComponentIr               v0 = x       v1 = y       v2 = cin
                               └────────────┼────────────┘
                                            ▼
  advice[0]                      carries(x,y,cin) → v19
                                            │
  applications[0]       carry_terms(v0, v1, v2, v19)        carry_terms::apply_…
                             ┌──────────────┼──────────────┐
                             ▼              ▼              ▼
                        v20 incoming    v21 sum       v22 carry out
                             │              └───────┬──────┘
                             │                      ▼
                             │             WG1 returns [v21,v22]
                             │             record = [v0,v1,v2], no advice
                             ▼
  applications[1..4]    XOR v20 with each of v0, v1, v19    xor::apply_…
                             │          │          │
                             ▼          ▼          ▼
  boolean.rows[0]          v23 A      v24 B      v25 C       A & B = C
                             └──────────┼──────────┘
                                        ▼
  WG2 outputs            images [v23,v24,v25]    W [v0,v1,v19,v2]
```

| Input structure | Transformation | Concrete output |
|---|---|---|
| [BinaryDefinition](../../src/dsl/build/affine.rs#L143 "BinaryDefinition") for carry_terms | [Generate a typed wrapper](../../src/dsl/build/kernels.rs#L56 "BuiltProgram::emit_kernel_crates"), compile, [probe](../../src/dsl/build/affine.rs#L242 "probe") and coalesce runs | One callable kernel plus three affine outputs containing 2, 4 and 1 terms. [Kernel passes](kernels.md) |
| [ComponentIr](../../src/dsl/build/mod.rs#L177 "ComponentIr") with 26 value IDs | [Resolve producers and dependencies](../../src/dsl/build/execution.rs#L34 "ExecutionPlan::build") | ExecutionPlan with three input words, zero advice words and output offsets [0,1]. Pure advice is recomputed. |
| [Outputs and effects](../../src/dsl/build/sequential.rs#L424 "BuiltProgram::emit_family") | Select reachable nodes and [emit the visitor](../../src/dsl/build/sequential.rs#L578 "emit_leaf") | add_word::visit needs v19, v21 and v22. It emits no XOR applications for the gate. [WG1 passes](wg1.md) |
| [Layouts and target handles](../../src/dsl/build/wg2.rs#L251 "outputs") | Group pieces by destination, [sort stores and require operands](../../src/dsl/build/wg2.rs#L341 "emit_writer+18") | add_word::write needs v19, v20 and v23–25. It never materializes v21 or v22. [WG2 passes](wg2.md) |

## What extraction puts in the definition

The [native function](../../src/dsl/build/helpers/mod.rs#L66 "carry_terms") receives four arguments. The extracted terms below use formal argument numbers 0–3. Each application maps those arguments back to component IDs. All three constant vectors are zero.

```text
  output          extracted XOR contributions                 component ID
  incoming        arg2[0:1] → bit 0, arg3[0:63] → bits 1…63       v20
  sum             same two runs, plus arg0 and arg1 in full       v21
  carry out       arg3[63:64] → bit 0                             v22

  definition 0    carry_terms<64>       application 0  [0,1,2,19]
  definition 1    xor<64>               application 1  [0,20]
                                        application 2  [1,20]
                                        application 3  [19,20]
```

[Definition reuse](../../src/dsl/build/mod.rs#L414 "Builder::application+13") shares one XOR implementation. The three argument lists still require three different calls. The [installed terms](../../src/dsl/build/kernels.rs#L21 "BuiltProgram::install_extraction") feed matrix lowering. Generated witness functions use the native wrapper.

## What the shared emitter removes

[Emitter::require](../../src/dsl/build/codegen.rs#L230 "Emitter::require") takes one requested ID at a time. Its explicit stack holds a node and the next dependency to visit. A finished node is popped and [defined](../../src/dsl/build/codegen.rs#L250 "Emitter::define"). The two caches below have different keys and both reset for each emitted function.

```text
  WG1 request     defined IDs added      application calls emitted
  bind inputs     0,1,2                  —
  require 21      19,21                  carry_terms::apply_… → (a0_0,a0_1,a0_2)
  require 22      22                     reuse a0_2, mask to one bit

  WG2 store       defined IDs added      application calls emitted
  w[0],w[1],w[3]  0,1,2                  —
  w[2]            19                     pure carries, no affine call
  b0[0]           20,23                  carry_terms::apply_… then xor::apply_…(v0,v20)
  b1[0]           24                     xor::apply_…(v1,v20)
  b2[0]           25                     xor::apply_…(v19,v20)
```

[The application set](../../src/dsl/build/codegen.rs#L201 "Emitter::application") suppresses a second call for a sibling output. The defined set suppresses a second computation of an existing value. Both functions destructure all three kernel results. Only the requested outputs get value locals. This describes generated Rust before any optimization by rustc.

[Record loading](../../src/dsl/build/codegen.rs#L102 "Emitter::load_record") borrows whole words and masks partial final words in a local copy. [Expression emission](../../src/dsl/build/codegen.rs#L294 "Emitter::expression") splits terms [at either limb boundary](../../src/dsl/build/wiring.rs#L2 "chunks"), omits zero shifts and full masks, then XORs overlapping contributions. [Destination packing](../../src/dsl/build/wg2.rs#L200 "Output::assign") instead ORs disjoint pieces.

## Check against an execution

For x = 3, y = 2 and cin = 1 the generated WG1 returned **[6,0]**. The record held **[3,2,1]**. WG2 recomputed outgoing carries 3 and incoming carries 7. The resulting witness was **[3,2,3,1]** and the Boolean row was **[4,5,4]**. The relation is 4 & 5 = 4.

These IDs and word positions come from the arithmetic fixture. They can change with component definitions.

## How the same graph becomes two static matrix crates

The [code generation driver](../../xtask/src/codegen.rs#L128 "codegen+48") emits two additional representations alongside the executable tasklets. Both start from the extracted component. They answer different questions about the same Boolean row.

```text
  BuiltComponent     witness offsets in bits    x=0  y=64  outgoing=128  cin=192
       │
       ├─ matrices      keep formulas and applications
       │                RowBlock { abc: [23,24,25] } → follow formula IDs
       │
       └─ vspark        compose formulas from witness to image
                        count uses ← v23, v24, v25
                        build maps → dictionary IDs 4, 5, 7
```

[Formula export](../../src/dsl/build/export.rs#L54 "BuiltProgram::emit_matrices_crates+44") assigns dense formula IDs only to entries with a matrix expression. It rewrites application arguments and row targets through that mapping. Witness terms become physical part slices. This example retains the same IDs. Private entries in other components can shift them.

[V-SPARK read counting](../../src/dsl/build/vspark/lower.rs#L237 "count_reads") starts at the image targets and walks backward through extracted runs. For this row, v20 has three consumers, v19 has two, v0, v1 and v2 each have one. The sum and carry-out values v21 and v22 have zero. Neither needs a transform.

[Forward composition](../../src/dsl/build/vspark/lower.rs#L297 "transforms") builds only live transforms. Each [consume](../../src/dsl/build/vspark/lower.rs#L226 "Operand::consume") decrements a count and clears the saved value on its last use. A [whole-width XOR](../../src/dsl/build/vspark/lower.rs#L278 "apply+12") can take the larger block map on its last read. A whole helper result can move directly into its destination. [Image assembly](../../src/dsl/build/vspark/lower.rs#L338 "map_images") places the survivors into their physical rows.

```text
  selected dictionary entries      source coordinates are relative to each map

  #3   incoming from 65 bits        #1 at 0    XOR #2 at 64
                                      shift          insert cin
  #4   A from 193 bits              #0 at 0    XOR #3 at 128
  #5   B from 193 bits              #0 at 64   XOR #3 at 128
  #7   C from 193 bits              #6 at 128  XOR #2 at 192
                                      outgoing XOR shifted outgoing
```

The [hierarchy pass](../../src/dsl/build/vspark/hierarchy.rs#L118 "finish") groups placements by source and destination regions. [Inlining](../../src/dsl/build/vspark/subdivide.rs#L127 "ProgramMatrices::inline_single_use") removes eligible single-use nodes. In the [serialized dictionary](../../src/dsl/build/vspark/export.rs#L189 "BuiltProgram::emit_vspark_crates"), A and B share map 3. C combines two contributions from the same outgoing word into map 6. This is distinct from sharing the kernel call in generated Rust.
