# Witness generation

The [DSL compiler](compiler.md) emits two Rust crates. **WG1** discovers which components run and records their inputs and advice. **WG2** reads those records and materializes the witness and gate and permutation images. Root outputs are returned separately. Links into the emitters point to the Rust templates that define the generated functions.

## Sequential discovery and flat records

One run owns its worker queue. Each visitor selects a path and completes its record before it returns.

```mermaid
sequenceDiagram
    participant A as Caller
    participant G as WG1
    participant S as Execution context
    participant W as WG2
    participant B as Workers
    A->>G: 1. Start root with state and inputs
    G->>S: 2. Initialize the run
    S->>G: 3. Enter the root visitor
    G->>S: 4. Record the selected path
    S->>G: 5. Drain queued workers
    G->>A: 6. Return records and root outputs
    A->>W: 7. Borrow records for allocation
    W->>A: 8. Return Prepared with buffers
    A->>W: 9. Move Prepared into write
    W->>B: 10. Assign disjoint destinations
    B->>W: 11. Write rows and finish all work
    W->>A: 12. Return owned Witness
```

| Step | Source | Lifetime and handoff |
|---|---|---|
| 1 | [Entry](../../src/dsl/build/sequential.rs) | The caller lends mutable state and input words. |
| 2 | [Execution](../../witness-runtime/src/discovery.rs) | One queue per root. |
| 3 | [Visitor](../../src/dsl/build/sequential.rs) | State changes and synchronous calls run in source order. |
| 4 | [RecordSink](../../witness-runtime/src/discovery.rs) | The sink gets the selected index, saved inputs and saved results. |
| 5 | [Worker loop](../../src/dsl/build/sequential.rs) | Workers run in issue order. |
| 6 | [generate](../../src/dsl/build/advice.rs#L132 "BuiltProgram::emit_generate"), [Frozen](../../witness-runtime/src/discovery.rs#L60 "Frozen") | The convenience wrapper returns records and outputs. When persistent handles need resolution, the wrapper retains state with the records in `Frozen`. |
| 7 | [allocate](../../src/dsl/build/wg2.rs#L116 "ENTRY+12"), [AllocationPlan](../../witness-runtime/src/allocation.rs#L251 "AllocationPlan::new") | The plan counts instances and stores indices grouped by component. The caller still owns the records. |
| 8 | [Prepared](../../src/dsl/build/wg2.rs#L109 "ENTRY+5") | The returned value owns the plan, workers and uninitialized buffers. Its lifetime is bounded by the record borrow. |
| 9 | [write](../../src/dsl/build/wg2.rs#L125 "ENTRY+21") | The writer consumes and unpacks `Prepared`. |
| 10 | [batches](../../witness-runtime/src/allocation.rs#L290 "AllocationPlan::batches"), [Workers::run](../../witness-runtime/src/distribution.rs#L246 "Workers::run") | Each batch pairs record indices with exclusive output slices. A single thread can process all batches locally. |
| 11 | [write_batch](../../src/dsl/build/wg2.rs#L159 "ENTRY+55"), [generated stores](../../src/dsl/build/wg2.rs#L323 "emit_writer"), [join](../../witness-runtime/src/distribution.rs#L292 "Workers::run+46") | Component writers borrow input and advice slices. All workers finish before the buffers can become initialized images. |
| 12 | [finish](../../src/dsl/build/wg2.rs#L154 "ENTRY+50"), [Images](../../witness-runtime/src/allocation.rs#L48 "Images") | The result owns component ranges and nine buffers, one witness, three Boolean, three field and two permutation. No record borrow survives in the result. |

## Synchronous discovery and grouped records

The same generated visitor accepts a vector or a grouped record sink. Independent producers can append to separate streams. Steps 13–14 repeat for each root.

```mermaid
sequenceDiagram
    participant A as Caller
    participant G as Direct WG1
    participant R as Record groups
    participant W as WG2
    participant P as Prover
    A->>G: 13. Lend a group for one root
    G->>R: 14. Append inputs and advice
    A->>W: 15. Lend groups and move prior Witness
    W->>W: 16. Partition buffers into jobs
    W->>W: 17. Run jobs and check completion
    W->>A: 18. Return replacement Witness
    A->>P: 19. Pack borrowed witness frames
    A->>P: 20. Move packed words and lend images
```

| Step | Source | Lifetime and handoff |
|---|---|---|
| 13 | [wg1_into](../../src/dsl/build/sequential.rs#L335 "BuiltProgram::direct_wg1+146") | The producer owns the sink across calls. Each call returns its own root outputs. |
| 14 | [record emission](../../src/dsl/build/sequential.rs#L559 "emit_leaf"), [Records::record](../../witness-runtime/src/allocation/grouped.rs#L60 "Records::record") | Each component stream copies the row and increments its count, including for zero-width rows. |
| 15 | [write_groups](../../src/dsl/build/wg2.rs#L50 "BuiltProgram::emit_wg2_crates+38"), [write_groups_inner](../../src/dsl/build/wg2.rs#L144 "ENTRY+40") | Groups are read-only during writing. Persistent programs supply frozen state with them. The previous witness is optional. |
| 16 | [grouped::write_group_chunks](../../witness-runtime/src/allocation/grouped.rs#L296 "write_group_chunks"), [buffer reuse](../../witness-runtime/src/allocation.rs#L67 "Buffers::new") | Each equally sized buffer can be reused. Jobs receive disjoint destinations in component order, then producer order. |
| 17 | [Job::run](../../witness-runtime/src/allocation/grouped.rs#L223 "Job::run"), [schedule check](../../witness-runtime/src/allocation/grouped.rs#L391 "write_inner+47") | The caller supplies the scheduling callback. Each job takes its destination once and records completion after writing. |
| 18 | [finish](../../src/dsl/build/wg2.rs#L149 "ENTRY+45"), [reuse example](../../examples/xmss/src/lib.rs#L65 "WitnessGenerator::generate+16") | The replacement owns the images. Group storage can be cleared and retained for a later batch. |
| 19 | [pack_wg2](../../src/protocol/prover/pack.rs#L75 "pack_wg2") | The packer borrows ranges and witness words, then returns a header and a separate owned vector of packed words. |
| 20 | [Wg2](../../src/protocol/prover/generated.rs#L8 "Wg2"), [prove_wg2](../../src/protocol/prover/mod.rs#L102 "Protocol::prove_wg2") | The prover consumes the packed vector. The caller keeps the witness alive while the prover borrows its ranges and images alongside the generated tuple widths. |
