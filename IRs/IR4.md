# IR4 — what an application can request

We want to check a computation that can make nested calls, use private memory and undo changes to shared storage. The application specifies what one step may do. IR4 checks that all steps together describe a possible execution. We leave the instruction set to the application.

## Definition 1. Step and execution

Fix a set `HotState` of states passed from one step to the next and a set `Result` of possible answers. Imagine a directed graph with a vertex for each running state and a terminal vertex for each answer.

An **edge** is one proposed step in this graph. Write it as

    source  ── commands ──▶  go nextState    or    source  ── commands ──▶  halt result

The label is the ordered list of commands completed during the step. It may be empty. A read includes its claimed answer, so a step can use the answer to decide where to go. A step can perform several commands, including a call or return. The paper uses an edge in an RCS witness tree for a call between component instances. Here the graph describes application execution.

In Lean, [Dispatch.Edge](../ZoltraakEVM/ZkEvm/Dispatch.lean#L8-L22) calls the three parts `src`, `events` and `dst`. [Slices.Program](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L9-L12) takes the events to be IR4 commands. An **execution** is a finite path starting at the claimed input and ending at the claimed result. Every continuing edge must lead to the source of the next edge. A terminal vertex has no outgoing edges.

## Definition 2. Program

A **claim** pairs the initial hot state with a proposed final result. A [program](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L9-L18) specifies three things.

1. `boundary` assigns the depth limit, cold and RAM defaults, initial and final maps for both shared stores, and the root outcome to each claim.
2. `rootInput` assigns an immutable input list to each claim.
3. `legal` selects the allowed edges. For instance, it can require that the destination contains a value returned by a read.

Each physical conformation fixes its command count. The same program can have different implementations.

A **frame** is one invocation, from entry until return. It owns its cold fields and named resources. The current frame is active. To suspend it we save a pair consisting of its hot state and a `Continuation`, the application data needed to resume the caller. `ColdValue` is the type of a cold field. `Key` and `Value` give the domain and range of both shared maps. RAMlets and Stacklets also hold values of type `Value`.

## Definition 3. Commands

A **region** names a RAMlet in the current frame and gives a starting offset and length in cells. A **slice** is the immutable list captured from such a region. The input slice is calldata. The return slice is the most recent returndata, initially empty.

| [Command](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L8-L24) | Meaning |
|---|---|
| `act request` | Issue one resource request in the active frame. |
| `enter saved input destination` | Check depth, suspend the caller, save the destination, checkpoint the transaction and start a fresh frame with the input slice. |
| `leave saved outcome output` | Match the saved pair, retire the child and resume the parent. Replace returndata with the output slice and copy the prefix that fits in the destination. |
| `inputRead index reply` | Check the input value, using the RAM default beyond the end. |
| `returnRead index reply` | Require an in-range index and check the returned value. |
| `inputSize length` | Check the exact input length. |
| `returnSize length` | Check the entire returned length, including any uncopied suffix. |
| `clearReturn` | Discard the previous return buffer, for instance on a call attempt that never enters a child. |

`saved` pairs a hot state with an application continuation. Success releases the checkpoint. Revert and fault restore it. A fault requires zero output length. A revert may return data. The root has an implicit checkpoint closed by the outcome specified for the claim. The application binds the saved state, policy, result and any gas or memory expansion checks.

## Requests inside `act`

| [Request](../ZoltraakEVM/ZkEvm/IR/Context.lean#L12-L40) | Operations | Address and lifetime |
|---|---|---|
| `cold op` | `read field value`, `write field value` | One table per frame, numbered fields, initial `coldDefault`. |
| `ram name op` | `read address value`, `write address value` | One RAMlet per (frame, name), natural-number addresses, initial `zero`. |
| `stack name op` | [Stack operations](IR2.md) | One initially empty Stacklet per (frame, name). |
| `ordinary op` | `read key value`, `write key value` | Shared map, bound endpoints, survives all rollbacks. |
| `transactional op` | `read key value`, `write key value` | Separate shared map with one nested rollback domain. A parent can undo committed child writes. |

A **local name** is a natural number chosen by the application. RAMlet 0 and Stacklet 0 are distinct. The program cannot specify a frame ID or access the compiler's private stacks. A key can include a store ID to partition a shared map. There is no instruction to enumerate a map, select another frame's locals directly, or allocate a cross-frame pointer.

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

The [trace](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L28-L41) combines the boundary, root input and concatenated commands. [Acceptance](../ZoltraakEVM/ZkEvm/IR/Slices.lean#L64-L88) checks the frame memory and slice rules on the whole sequence. The original checker receives the remaining commands, including every enter and leave, so it still verifies the saved pair, depth and shared stores.

## From edges to components

A **component** checks one step using a fixed number of command slots. A **visit** is one use of such a component. An application chooses a family of physical variants called conformations. See [Conformations](Conformations.md) for the planner, optimistic and exceptional paths, and the statement of the final equivalence.

The [original theorem](../ZoltraakEVM/ZkEvm/IR/Program.lean#L113-L115) covers the base language with variants chosen by command count. The [extended statement](../ZoltraakEVM/ZkEvm/IR/Conformations.lean#L80-L87) remains open.

[All levels](README.md) · [Lower IR4 to IR3](IR4-lowering.md)
