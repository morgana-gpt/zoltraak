# Witness generation

The [DSL compiler](compiler.md) emits two Rust crates. **WG1** discovers which components run and records their inputs and advice. **WG2** reads those records and materializes the witness and gate and permutation images. Root outputs are returned separately. Links into the emitters point to the Rust templates that define the generated functions.

## Scheduled discovery and flat records

Read down for one invocation. Steps 3–4 repeat as work becomes ready. A pure entry can [create a single record directly](../../src/dsl/build/wg1.rs#L97 "BuiltProgram::emit_wg1+84") and skip scheduling. The synchronous route below can also produce a flat vector and join at step 6.

```mermaid
sequenceDiagram
    participant A as Caller
    participant G as WG1
    participant S as Discovery scheduler
    participant W as WG2
    participant B as Workers
    A->>G: 1. Start root with state and inputs
    G->>S: 2. Create scheduler and root frame
    S->>G: 3. Run a ready tasklet
    G->>S: 4. Publish values and wake dependents
    S->>G: 5. Return frames and release scheduler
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
| 1 | [wg1](../../src/dsl/build/wg1.rs#L173 "BuiltProgram::emit_wg1+160") | The caller lends mutable state and input words. The generated entry initializes the root. |
| 2 | [execute](../../witness-runtime/src/discovery.rs#L1047 "Scheduler::execute+23"), [enqueue](../../witness-runtime/src/discovery.rs#L788 "Scheduler::enqueue") | Each run owns its frames, routes, counters and jobs. The root output array belongs to WG1. |
| 3 | [job loop](../../witness-runtime/src/discovery.rs#L1061 "Scheduler::execute+37"), [tasklet dispatch](../../src/dsl/build/wg1.rs#L137 "BuiltProgram::emit_wg1+124") | A tasklet borrows the state and scheduler for one invocation. |
| 4 | [publication](../../witness-runtime/src/discovery.rs#L835 "Scheduler::publish_delivery"), [wake](../../witness-runtime/src/discovery.rs#L967 "Scheduler::wake") | Publication can make other groups ready. Nested dispatch can [enqueue a new frame](../../witness-runtime/src/discovery.rs#L599 "Scheduler::dispatch"). |
| 5 | [completion check](../../witness-runtime/src/discovery.rs#L1074 "Scheduler::execute+50"), [frame transfer](../../witness-runtime/src/discovery.rs#L1112 "Scheduler::execute+88") | The job loop must resolve all dependencies. Frames move out as records. Scheduling data ends here. |
| 6 | [generate](../../src/dsl/build/advice.rs#L131 "BuiltProgram::emit_generate"), [Frozen](../../witness-runtime/src/discovery.rs#L119 "Frozen") | The convenience wrapper returns records and outputs. When persistent handles need resolution, the wrapper retains state with the records in `Frozen`. |
| 7 | [allocate](../../src/dsl/build/wg2.rs#L90 "ENTRY+12"), [AllocationPlan](../../witness-runtime/src/allocation.rs#L197 "AllocationPlan::new") | The plan counts instances and stores indices grouped by component. The caller still owns the records. |
| 8 | [Prepared](../../src/dsl/build/wg2.rs#L83 "ENTRY+5") | The returned value owns the plan, workers and uninitialized buffers. Its lifetime is bounded by the record borrow. |
| 9 | [write](../../src/dsl/build/wg2.rs#L112 "ENTRY+34") | The writer consumes and unpacks `Prepared`. |
| 10 | [batches](../../witness-runtime/src/allocation.rs#L236 "AllocationPlan::batches"), [Workers::run](../../witness-runtime/src/distribution.rs#L234 "Workers::run") | Each batch pairs record indices with exclusive output slices. A single thread can process all batches locally. |
| 11 | [write_batch](../../src/dsl/build/wg2.rs#L146 "ENTRY+68"), [generated stores](../../src/dsl/build/wg2.rs#L310 "emit_writer"), [join](../../witness-runtime/src/distribution.rs#L280 "Workers::run+46") | Component writers borrow input and advice slices. All workers finish before the buffers can become initialized images. |
| 12 | [finish](../../src/dsl/build/wg2.rs#L141 "ENTRY+63"), [Images](../../witness-runtime/src/allocation.rs#L48 "Images") | The result owns component ranges and nine buffers, one witness, three Boolean, three field and two permutation. No record borrow survives in the result. |

## Synchronous discovery and grouped records

The [WG1 emitter](../../src/dsl/build/wg1.rs#L71 "BuiltProgram::emit_wg1+58") selects direct calls when a component contains a synchronous call or loop. The generated code accepts a record sink. A [vector sink](../../src/dsl/build/sequential.rs#L155 "BuiltProgram::direct_wg1+45") leads back to the flat route. A grouped sink lets independent producers append to separate streams. Steps 13–14 repeat for each root. Steps 19–20 also apply after step 12 when the caller continues to the [prover](proof.md).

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
| 13 | [wg1_into](../../src/dsl/build/sequential.rs#L152 "BuiltProgram::direct_wg1+42") | The producer owns the sink across calls. Each call returns its own root outputs. |
| 14 | [record emission](../../src/dsl/build/sequential.rs#L257 "emit_direct+58"), [Records::record](../../witness-runtime/src/allocation/grouped.rs#L59 "Records::record") | Each component stream copies the row and increments its count, including for zero-width rows. |
| 15 | [write_groups](../../src/dsl/build/wg2.rs#L44 "BuiltProgram::emit_wg2+36"), [write_groups_inner](../../src/dsl/build/wg2.rs#L131 "ENTRY+53") | Groups are read-only during writing. Persistent programs supply frozen state with them. The previous witness is optional. |
| 16 | [grouped::write](../../witness-runtime/src/allocation/grouped.rs#L110 "write"), [buffer reuse](../../witness-runtime/src/allocation.rs#L67 "Buffers::new") | Each equally sized buffer can be reused. Jobs receive disjoint destinations in component order, then producer order. |
| 17 | [Job::run](../../witness-runtime/src/allocation/grouped.rs#L101 "Job::run"), [schedule check](../../witness-runtime/src/allocation/grouped.rs#L145 "write+35") | The caller supplies the scheduling callback. Each job takes its destination once and records completion after writing. |
| 18 | [finish](../../src/dsl/build/wg2.rs#L136 "ENTRY+58"), [reuse example](../../examples/xmss/src/lib.rs#L53 "WitnessGenerator::generate+16") | The replacement owns the images. Group storage can be cleared and retained for a later batch. |
| 19 | [pack_wg2](../../src/verifier/prover/pack.rs#L75 "pack_wg2") | The packer borrows ranges and witness words, then returns a header and a separate owned vector of packed words. |
| 20 | [Wg2](../../src/verifier/prover/generated.rs#L7 "Wg2"), [prove_wg2](../../src/verifier/prover/mod.rs#L50 "Verifier::prove_wg2") | The prover consumes the packed vector. The caller keeps the witness alive while the prover borrows its ranges and images alongside the generated tuple widths. |
