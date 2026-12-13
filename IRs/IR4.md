# IR4 — what an application can request

We want to check a computation that can make nested calls, use private memory and undo changes to shared storage. The application specifies what one step may do. IR4 checks that all steps together describe a possible execution. We leave the instruction set to the application.

## Definition 1. Step and execution

Fix a set `HotState` of states passed from one step to the next and a set `Result` of possible answers. Imagine a directed graph with a vertex for each running state and a terminal vertex for each answer.

An **edge** is one proposed step in this graph. Write it as

    source  ── commands ──▶  go nextState    or    source  ── commands ──▶  halt result

The label is the ordered list of commands completed during the step. It may be empty. A read includes its claimed answer, so a step can use the answer to decide where to go. A step can perform several commands, including a call or return. The paper uses an edge in an RCS witness tree for a call between component instances. Here the graph describes application execution.

In Lean, [Dispatch.Edge](../ZoltraakEVM/ZkEvm/Dispatch.lean#L8-L22) calls the three parts `src`, `events` and `dst`. [Edge4](../ZoltraakEVM/ZkEvm/IR/Program.lean#L14-L16) takes the events to be IR4 commands. An **execution** is a finite path starting at the claimed input and ending at the claimed result. Every continuing edge must lead to the source of the next edge. A terminal vertex has no outgoing edges.

## Definition 2. Program

A [Program](../ZoltraakEVM/ZkEvm/IR/Program.lean#L18-L22) specifies four things.

1. `boundary` assigns the resource conditions to each claim. These include the depth limit, cold and RAM defaults, initial and final maps for both shared stores, and the root outcome.
2. `legal` selects the allowed edges. For instance, it can require that the destination contains the value returned by a read.
3. `ports` bounds how many commands a single edge may complete.
4. `fits` proves that every legal edge obeys this bound.

A **frame** is one invocation, from entry until return. It owns its cold fields and named resources. The current frame is active. To suspend it we save a pair consisting of its hot state and a `Continuation`, the application data needed to resume the caller. `ColdValue` is the type of a cold field. `Key` and `Value` give the domain and range of both shared maps. RAMlets and Stacklets also hold values of type `Value`.

## Definition 3. Commands

The following are the three [command constructors](../ZoltraakEVM/ZkEvm/IR/Control.lean#L10-L13).

| Command | Meaning |
|---|---|
| `act request` | Issue one request in the active frame. |
| `enter (hot, continuation)` | Check depth, suspend the caller, open a transactional checkpoint and allocate a fresh frame. |
| `leave (hot, continuation) why` | Match the entire saved pair, resume the parent and retire the child. `success` releases the checkpoint. `reverted` and `fault` restore it. |

The root opens an implicit checkpoint and closes it at the outcome bound to the claim. A root halt is an edge destination. A return value, call policy, and the relation between the saved hot state and the caller's actual state belong to the application rule.

## Requests inside `act`

| [Request](../ZoltraakEVM/ZkEvm/IR/Context.lean#L12-L40) | Operations | Address and lifetime |
|---|---|---|
| `cold op` | `read field value`, `write field value` | One table per frame, numbered fields, initial `coldDefault`. |
| `ram name op` | `read address value`, `write address value` | One RAMlet per (frame, name), natural-number addresses, initial `zero`. |
| `stack name op` | [Stack operations](IR2.md) | One initially empty Stacklet per (frame, name). |
| `ordinary op` | `read key value`, `write key value` | Shared map, bound endpoints, survives all rollbacks. |
| `transactional op` | `read key value`, `write key value` | Separate shared map with one nested rollback domain. A parent can undo committed child writes. |

A **local name** is a natural number chosen by the application. RAMlet 0 and Stacklet 0 are distinct. The program cannot specify a frame ID or access the compiler's private stacks. A key can include a store ID to partition a shared map. There is no instruction to enumerate a map, read another frame's locals, or allocate a cross-frame pointer.

## Stacklet operations

The list head is the top. [Stack.step](../ZoltraakEVM/ZkEvm/IR/Stack.lean#L10-L21) accepts exactly these changes.

| Operation | Check and effect |
|---|---|
| `replace removed inserted` | Require the stack to equal `removed ++ tail`, then leave `inserted ++ tail`. Push uses `replace [] [v]`. Pop uses `replace [v] []`. |
| `peek depth value` | Check the word at zero-based depth without changing the stack. |
| `height n` | Check exact height without changing the stack. |
| `reset` | Drop all entries without reading them. |

Failed checks reject a proposed witness. To model a program fault the application must supply a valid fault transition, including evidence such as a height reply. There is no built-in stack limit, opcode table or permission primitive.

## Definition 4. Acceptance

A [claim](../ZoltraakEVM/ZkEvm/Pipeline.lean#L10-L24) specifies an input and a result. It holds if there exists an execution with the following two properties.

1. Every edge satisfies `legal`.
2. Concatenating the edge labels in path order gives commands that satisfy the boundary conditions and resource rules.

The distinction matters for a read. An edge may correctly add one to its claimed reply, yet the entire execution fails if the last write supplied a different value.

Lean calls the boundary together with the concatenated commands [IR4](../ZoltraakEVM/ZkEvm/IR/Context.lean#L65-L67). [IR4.accepts](../ZoltraakEVM/ZkEvm/IR/Context.lean#L87-L98) checks property 2 by requiring a consistent assignment of frame identifiers. [Program.policy](../ZoltraakEVM/ZkEvm/IR/Program.lean#L58-L66) combines both properties.

## From edges to components

A **component** checks the local rule for one step using a fixed number of command slots. A **visit** is one use of such a component. The [compiler](../ZoltraakEVM/ZkEvm/IR/Program.lean#L29-L40) creates one family with a variant for each count from zero through `ports`. A variant is also called a conformation. The planner chooses the variant with exactly as many slots as the edge has commands. The resource checks use the same ordered commands, including the replies.

**Theorem.** For each program and claim, such an execution exists if and only if the compiled local checks admit a witness satisfying the single tagged permutation. [Program.correct](../ZoltraakEVM/ZkEvm/IR/Program.lean#L95-L115) proves this for unbounded finite histories.

[All levels](README.md) · [Lower IR4 to IR3](IR4_lowering.md)
