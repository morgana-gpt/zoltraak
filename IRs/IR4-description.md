# IR4 — what an application can request

A [program](../ZoltraakEVM/ZkEvm/IR/Program.lean#L16-L32) supplies a relation on edges. Each edge contains incoming hot state, an ordered list of completed commands and either the next hot state or a terminal result. The program bounds the command count per edge. The compiler selects a fixed-port component by that count. A read includes a proposed reply. The local rule may branch on the reply and the service checks it.

The following are the three [command constructors](../ZoltraakEVM/ZkEvm/IR/Control.lean#L9-L13).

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
| `stack name op` | Stack operations below | One initially empty Stacklet per (frame, name). |
| `ordinary op` | `read key value`, `write key value` | Shared map, bound endpoints, survives all rollbacks. |
| `transactional op` | `read key value`, `write key value` | Separate shared map with one nested rollback domain. A parent can undo committed child writes. |

A **local name** is a natural number chosen by the application. RAMlet 0 and Stacklet 0 are distinct. The program cannot specify a frame ID or access the compiler's private stacks. A key can include a store ID to partition a shared map. There is no instruction to enumerate a map, read another frame's locals, or allocate a cross-frame pointer.

## Stacklet operations

The list head is the top. [Stack.step](../ZoltraakEVM/ZkEvm/IR/Stack.lean#L10-L21) accepts exactly these changes.

| Operation | Check and effect |
|---|---|
| `replace xs ys` | Require the stack to equal `xs ++ tail`, then leave `ys ++ tail`. Push uses `replace [] [v]`. Pop uses `replace [v] []`. |
| `peek depth value` | Check the word at zero-based depth without changing the stack. |
| `height n` | Check exact height without changing the stack. |
| `reset` | Drop all entries without reading them. |

Failed checks reject a proposed witness. To model a program fault the application must supply a valid fault transition, including evidence such as a height reply. There is no built-in stack limit, opcode table or permission primitive.

[All levels](README.md) · [Lower IR4 to IR3](IR4-lowering.md)
