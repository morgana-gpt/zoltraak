# From logical steps to component visits

> This page covers the earlier sequential slice model. See [the current IR4](Core.md#ir4) and [lowering witnesses](Core.md#first-lowering) for the prototype.

A [program](IR4.md#program) specifies which [steps](IR4.md#step) are legal. Here we define how the verifier checks one such step.

## Component

A [component](../ZoltraakEVM/ZkEvm/Components.lean#L10-L20) is a local check with a fixed number of [command](IR4.md#command) slots. It checks the incoming [hot state](IR4.md#hot-state), ordered commands, destination and incoming and outgoing [layouts](#layout).

## Family

A family groups the [components](#component) available for a given [hot state](IR4.md#hot-state). The implementation selects the family from that hot state.

## Tag

A tag is an index into the implementation's finite table of [components](#component). The tag determines the component's [family](#family) and command count.

## Conformation

A conformation is one [component](#component) identified by its [tag](#tag) within a [family](#family). Several conformations can have the same number of command slots.

## Layout

A layout describes how the [hot state](IR4.md#hot-state) is represented between [visits](#visit). Use the one-element type when all visits use the same representation.

## Visit

A [visit](../ZoltraakEVM/ZkEvm/Dispatch.lean#L24-L29) is one use of a [conformation](#conformation). It records the [step](IR4.md#step), incoming [layout](#layout), [tag](#tag) and outgoing layout.

## Planner

The [planner](../ZoltraakEVM/ZkEvm/Dispatch.lean#L48-L57) chooses a [tag](#tag) and outgoing [layout](#layout) given an incoming layout and a completed [step](IR4.md#step). It also specifies which layouts are admissible at each point.

## Implementation

An [implementation](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L14-L22) supplies a finite table of [components](#component), a [family](#family) selector, an initial [layout](#layout) and a [planner](#planner).

### Choosing a conformation

For instance, consider a load that charges 100 gas before checking the stack. The [original design](../ZoltraakEVM/REPORT.md#L13-L19) gives the following possible bodies. These are design examples, independent of the IR instruction set.

| Conformation | Local evidence | Completed resource commands |
|---|---|---|
| Optimistic | Sufficient gas, correct arithmetic on gas and correct continuation | Pop key, read slot, push reply |
| Insufficient gas | Gas below 100, correct fault destination | None |
| Empty stack | Sufficient gas, correct fault destination | Check height zero |

If a fault handler itself needs commands, those commands belong to the handler's [step](IR4.md#step) or must be counted on the faulting step. A witness cannot simply assert that execution failed.

## Admissible choices

Let T be the [program](IR4.md#program)'s legal [step](IR4.md#step) predicate. Write C(tag, layout, step, nextLayout) when the [component](#component) belongs to the [family](#family) selected by the initial [hot state](IR4.md#hot-state) of this step and accepts this [visit](#visit). Write A(layout, destination) for the [planner](#planner)'s admissibility predicate.

[Valid](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L25-L30) requires three properties.

1. Every accepted visit implies T(step), even for a tag chosen by an adversary.
2. For each legal step at an admissible input layout the planner produces an accepted visit whose output layout remains admissible.
3. Each input admits the initial layout.

**Open statement (SelectionCorrect).** At every admissible input layout,

    T(step) ↔ ∃ tag nextLayout,
      C(tag, layout, step, nextLayout) ∧ A(nextLayout, destination(step)).

The planner sees the completed step, including read replies. [Conformations](#conformation) may overlap. The verifier never needs to show that a cheaper conformation failed. [LocalExact and SelectionCorrect](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L32-L41) state the result.

## Witness

A witness supplies a first [tag](#tag), a list of [visits](#visit), the ordered [commands](IR4.md#command), slice events and resource messages. Every visit must satisfy its component. The [target](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L56-L76) merges three balances.

* [Control tickets](IR0.md#control-ticket) connect each visit to the next, starting with the claimed input and initial layout.
* [Numbered packets](IR0.md#numbered-packet) bind the completed commands and final result to their order.
* The same commands drive the slice and journal lowerings, whose resource messages use separate tags.

**Open statements.** FusionCorrect equates this single balance with separate control and service checks. [Correct](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L78-L87) states that for every valid implementation and claim, the [program](IR4.md#program) accepts the [claim](IR4.md#claim-acceptance) exactly when the target admits a witness. The statement concerns finite histories without a predetermined capacity. It leaves the concrete opcode families and physical field encoding to the application.

[IR4](IR4.md) · [IR4 to IR3](IR4-lowering.md) · [IR0](IR0.md)
