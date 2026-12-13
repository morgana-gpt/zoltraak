# From logical steps to component visits

An application defines which steps are legal. An implementation decides which physical components can witness those steps. This distinction lets a common execution path pay only for the checks it needs.

## Definition 1. Family and conformation

Fix a [logical program](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L9-L12). A **family** groups the implementations available at a given hot state. A **conformation** is a member of that family with a tag, a fixed number of command slots and a local relation. A **layout** describes how the current state is represented between visits. Use the one-element type when all visits use the same representation.

A [physical implementation](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L14-L22) supplies a finite table of components, a family selector, an initial layout and a planner. The [component relation](../ZoltraakEVM/ZkEvm/Components.lean#L10-L37) sees the input, incoming layout, ordered commands, destination and outgoing layout. The tag determines the number of commands. Several tags may have the same count.

For instance, consider a load that charges 100 gas before checking the stack. The [original design](../ZoltraakEVM/REPORT.md#L13-L19) gives the following possible bodies. These are design examples, independent of the IR instruction set.

| Conformation | Local evidence | Completed resource commands |
|---|---|---|
| Optimistic | Sufficient gas, correct arithmetic on gas and correct continuation | Pop key, read slot, push reply |
| Insufficient gas | Gas below 100, correct fault destination | None |
| Empty stack | Sufficient gas, correct fault destination | Check height zero |

If a fault handler itself needs commands, those commands belong to the handler's edge or must be counted on the faulting edge. A witness cannot simply assert that execution failed.

## Definition 2. Admissible choices

Let T be the logical step predicate. Write C(tag, layout, edge, nextLayout) when the selected component belongs to the input's family and accepts this visit. Write A(layout, state) for the planner's layout invariant.

[Valid](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L25-L30) requires three properties.

1. Every accepted visit implies T(edge), even for a tag chosen by an adversary.
2. For each legal edge at an admissible input layout the planner produces an accepted visit whose output layout remains admissible.
3. Each input admits the initial layout.

**Open statement (SelectionCorrect).** At every admissible input layout,

    T(edge) ↔ ∃ tag nextLayout,
      C(tag, layout, edge, nextLayout) ∧ A(nextLayout, edge.dst).

The planner sees the completed edge, including read replies. Alternatives may overlap. The verifier never needs to show that a cheaper alternative failed. [LocalExact and SelectionCorrect](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L32-L41) state the result.

## Definition 3. The final witness

A witness supplies a first tag, a list of visits, the ordered commands, slice events and resource messages. Every visit must satisfy its component. The [target](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L56-L76) merges three balances.

* Tickets connect each visit to the next, starting with the claimed input and initial layout.
* Packet numbers bind the completed commands and final result to their order.
* The same commands drive the slice and journal lowerings, whose resource messages use separate tags.

**Open statements.** FusionCorrect equates this single balance with separate control and service checks. [Correct](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L78-L87) states that for every valid implementation and claim, the logical program has an accepting execution exactly when the target admits a witness. The statement concerns finite histories without a predetermined capacity. It leaves the concrete opcode families and physical field encoding to the application.

[IR4](IR4.md) · [IR4 to IR3](IR4-lowering.md) · [IR0](IR0.md)
