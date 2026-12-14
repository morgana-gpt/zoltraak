# IR4 — specifying an application

> This page covers the earlier sequential slice model. See [the current IR4](Core.md#ir4) and [lowering witnesses](Core.md#first-lowering) for the prototype.

IR4 describes how an [application](#application) computes a [result](#result). The application defines what it can do in one [step](#step). IR4 checks how those steps fit together and whether the application's reads agree with its writes.

## Application

An application is the computation we want to specify. For example, an application could interpret a sequence of instructions. IR4 supplies rules for memory, storage and nested calls. The application supplies its instruction set and decides how much work one [step](#step) represents.

## Hot state

The hot state is the part of the [application](#application)'s data that it passes directly from one [step](#step) to the next. The application chooses its type, `HotState`. An interpreter might use a pair consisting of the program counter and remaining gas. It can keep memory and storage outside that pair and access them through [commands](#command).

## Result

A result is the value the [application](#application) produces when it finishes. The application chooses its type, `Result`. For example, a computation that counts items could use a natural number. A [reply](#reply) to a read during the computation has a different role.

## Command

A command records one operation that the [application](#application) asks IR4 to check, including any [reply](#reply). The [command list](#command-list) gives the complete set of operations. Lean defines them in [Slices.Command](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L16-L24).

### Reply

A reply is the value a [command](#command) claims to have read. Recording it lets the [program](#program) specify how the application uses it and lets IR4 check it against the resource that supplied it.

## Step

A step is one proposed transition of the [application](#application). It starts with a [hot state](#hot-state), performs a finite ordered list of [commands](#command), and either continues with the next hot state or terminates with a [result](#result). The list may be empty.

Formally, a step is one of the following triples.

    (hotState, commands, go nextHotState)
    (hotState, commands, halt result)

For example, suppose the hot state is a counter. One step reads address 12 of RAMlet 0 and adds the [reply](#reply) to the counter.

    (5, [act (ram 0 (read 12 7))], go 12)

The [program](#program) checks that 5 + 7 = 12. [Trace acceptance](#trace-acceptance) checks that the [RAMlet](IR1.md#ramlet) actually contained 7 at address 12. The same step can pass the arithmetic check and fail the read check.

Lean represents a step with [Dispatch.Edge](../ZoltraakEVM/ZkEvm/Dispatch.lean#L8-L22). Its fields `src`, `events` and `dst` are the three entries above. The name `Edge` here refers to this triple. The paper uses the same word for a call between [component](Conformations.md#component) instances.

## Claim

A [claim](../ZoltraakEVM/ZkEvm/Pipeline.lean#L10-L12) pairs an initial [hot state](#hot-state) with a proposed [result](#result). It asserts that the [application](#application) can produce that result starting from that hot state.

## Program

A program specifies an [application](#application) in IR4. [Slices.Program](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L9-L12) has three fields.

| Field | Meaning |
|---|---|
| `legal` | Predicate on a single [step](#step). A step is legal when it satisfies this predicate. |
| `boundary` | Function assigning [boundary conditions](#boundary-conditions) to each [claim](#claim). |
| `rootInput` | Function assigning the [root input](#root-input) to each [claim](#claim). |

### Boundary conditions

The [boundary conditions](../ZoltraakEVM/ZkEvm/IR/Context.lean#L25-L33) specify the nesting limit for [frames](#frame), the default values for [cold fields](#cold-field) and [RAMlets](IR1.md#ramlet), the initial and final contents of both [shared stores](#shared-store), and the [outcome](#outcome) of the root frame.

### Root input

The root input is the immutable list supplied to the root [frame](#frame). It is determined by the [claim](#claim). It can contain data too large to carry in the [hot state](#hot-state).

## Execution

An execution for a [program](#program) and a [claim](#claim) is a nonempty finite sequence of legal [steps](#step) satisfying three conditions.

1. The first step starts with the claim's initial [hot state](#hot-state).
2. Each step except the last ends with `go nextHotState`. The following step starts with exactly that hot state.
3. The last step ends with `halt result`, where the [result](#result) equals the claim's result.

### Trace

The [trace](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L28-L31) of an [execution](#execution) consists of its [boundary conditions](#boundary-conditions), its [root input](#root-input) and the concatenation of all its [command](#command) lists in order. The trace retains the [replies](#reply) and forgets the boundaries between steps.

### Trace acceptance

IR4 accepts a [trace](#trace) when all its [commands](#command) satisfy the rules below, all nested [frames](#frame) have returned and the [boundary conditions](#boundary-conditions) hold. [Slices.accepts](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L85-L88) combines the memory and [slice](#slice) checks with the checks for calls and the other resources.

### Claim acceptance

A [program](#program) accepts a [claim](#claim) if and only if there exists an [execution](#execution) for that program and claim whose [trace](#trace) satisfies [trace acceptance](#trace-acceptance). This is [source](../ZoltraakEVM/ZkEvm/Pipeline.lean#L18-L24) applied to [Slices.policy](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L80-L81).

## Frame

A frame is one invocation of the [application](#application). The first invocation is the root frame. The active frame performs the next [command](#command). A call suspends the active frame, called the parent, and activates a fresh frame, called the child. When the child returns, the parent becomes active again. Each frame owns its [cold fields](#cold-field), [RAMlets](IR1.md#ramlet) and [Stacklets](IR2.md#stacklet).

### Continuation

A continuation is application-defined data needed to resume a parent [frame](#frame). Its type is `Continuation`. For example, it could identify where to continue after a call.

### Saved pair

The [saved pair](../ZoltraakEVM/ZkEvm/IR/Context.lean#L19) consists of a [hot state](#hot-state) and a [continuation](#continuation). The [program](#program) specifies how to construct and use it. IR4 checks equality of the entire pair on return.

### Outcome

An [outcome](../ZoltraakEVM/ZkEvm/Context.lean#L9-L15) determines what happens to the [transactional store](IR3.md#transactional-store) when a [frame](#frame) finishes. Success releases its [snapshot](IR3.md#snapshot). Revert and fault restore it. A child returning with a fault must specify an empty output [region](#region). A revert may return data. The root frame opens an implicit snapshot and closes it according to the [boundary conditions](#boundary-conditions).

## Region

A [region](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L8-L12) selects consecutive cells of one [RAMlet](IR1.md#ramlet) in the active [frame](#frame). It gives a [local name](#local-name), a starting offset and a length in cells.

## Slice

A slice is an immutable list of values. The input slice of a child [frame](#frame) contains the values of the parent's input [region](#region) at entry. The root frame uses the [root input](#root-input). Each frame starts with an empty return slice. On return the child's output region supplies the parent's new return slice. In EVM terminology the input slice represents calldata and the return slice represents returndata.

## Command list

| [Command](#command) | Meaning |
|---|---|
| `act request` | Perform one [request](#request) in the active [frame](#frame). |
| `enter saved input destination` | Check the depth limit, suspend the parent, push the [saved pair](#saved-pair), remember the destination [region](#region), save a [snapshot](IR3.md#snapshot) and activate the child with its input [slice](#slice). |
| `leave saved outcome output` | Match the [saved pair](#saved-pair), apply the [outcome](#outcome) and resume the parent. Replace its return [slice](#slice) and copy the prefix that fits into the destination [region](#region). |
| `inputRead index reply` | Check the [reply](#reply) against the input [slice](#slice), using the RAMlet default beyond the end. |
| `returnRead index reply` | Require an in-range index and check the [reply](#reply) against the return [slice](#slice). |
| `inputSize length` | Check the exact input [slice](#slice) length. |
| `returnSize length` | Check the full return [slice](#slice) length, including any uncopied suffix. |
| `clearReturn` | Replace the return [slice](#slice) with the empty list, for example after a call attempt that never enters a child. |

## Request

A [request](../ZoltraakEVM/ZkEvm/IR/Context.lean#L12-L17) is the resource operation inside an `act` [command](#command). The [application](#application) chooses the types `ColdValue`, `Key` and `Value` used below.

### Cold field

A cold field is a numbered cell of type `ColdValue` belonging to one [frame](#frame). A fresh frame initializes every field to `coldDefault`.

### Local name

A local name is a natural number selecting a [RAMlet](IR1.md#ramlet) or [Stacklet](IR2.md#stacklet) within the active [frame](#frame). RAMlet 0 and Stacklet 0 are distinct. Two frames using RAMlet 0 have independent contents. A [request](#request) cannot specify another frame's identifier.

### Shared store

A shared store is a [store](IR1.md#store) accessible to every [frame](#frame). IR4 has two, both with keys of type `Key` and values of type `Value`. Writes to the ordinary store survive every [outcome](#outcome). The [transactional store](IR3.md#transactional-store) supports nested rollback.

### Request list

| [Request](#request) | Operations | Resource |
|---|---|---|
| `cold operation` | `read field reply`, `write field value` | [Cold field](#cold-field) |
| `ram name operation` | `read address reply`, `write address value` | [RAMlet](IR1.md#ramlet) selected by [local name](#local-name), initially filled with `zero` |
| `stack name operation` | [Stacklet operations](IR2.md#stacklet-history) | Initially empty [Stacklet](IR2.md#stacklet) selected by [local name](#local-name) |
| `ordinary operation` | `read key reply`, `write key value` | Ordinary [shared store](#shared-store) |
| `transactional operation` | `read key reply`, `write key value` | [Transactional store](IR3.md#transactional-store) |

A failed check rejects the [trace](#trace). To specify a fault, the [program](#program) must allow a legal [step](#step) that establishes the fault condition, for example by checking a Stacklet's height.

## Compilation

[Conformations](Conformations.md#conformation) implement [steps](#step). [IR4 lowering](IR4-lowering.md) translates [commands](#command) into resource histories. The [extended equivalence](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L80-L87) is open. The [original theorem](../ZoltraakEVM/ZkEvm/IR/Program.lean#L113-L115) covers the base language.

[All levels](README.md)
