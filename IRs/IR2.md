# IR2 — typed Stacklets

**Definition 1. Stacklet.** Fix a set of values. A Stacklet is a finite list of those values with a distinguished end called the top. We write the top first. A command can inspect one entry, check the length, replace a prefix or discard the list.

**Definition 2. Stacklet history.** A history is valid if we can start with the empty list and perform its commands in order according to the rules below. The final list can be arbitrary. Lean expresses this as existence of a final stack satisfying `Run Stack.step [] operations finalStack`.

IR2 adds this check as the [stack constructor](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L38) and retains [IR1](IR1.md)'s four constructors. One Stacklet can hold continuation records while another holds pairs of keys and old values.

| [Operation](../ZoltraakEVM/ZkEvm/IR/Stack.lean#L10-L21) | Precondition | Result |
|---|---|---|
| `replace removed inserted` | Current list is `removed ++ tail` | `inserted ++ tail` |
| `peek depth value` | Zero-based position depth exists and contains value | Unchanged |
| `height n` | Current length is n | Unchanged |
| `reset` | Always | Empty |

Push v with `replace [] [v]`. Pop v with `replace [v] []`. Exchange the top pair with `replace [a,b] [b,a]`. The prefix can be verified and replaced atomically. A mismatched prefix or a peek beyond the end rejects the history.

There is no intrinsic height limit. Any application-specific limit must be checked in its transition rules. Reset discards every logical entry, including entries whose values were never read.

[All levels](README.md) · [Lower IR2 to IR1](IR2-lowering.md)
