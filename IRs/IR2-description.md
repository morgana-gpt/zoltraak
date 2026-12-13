# IR2 — typed Stacklets

IR2 supports [all IR1 constructors](IR1-description.md) — `ram`, `kv`, `both` and `choose` — plus `stack ops`. A Stacklet holds values of one type. Different Stacklets can hold different types, including pairs of keys and old values, continuation records or numbers.

A Stacklet starts empty. The leftmost element is the top. The final contents are private.

| [Operation](../ZoltraakEVM/ZkEvm/IR/Stack.lean#L10-L21) | Precondition | Result |
|---|---|---|
| `replace xs ys` | Current list is `xs ++ tail` | `ys ++ tail` |
| `peek i v` | Zero-based position i exists and contains v | Unchanged |
| `height n` | Current length is n | Unchanged |
| `reset` | Always | Empty |

Push v with `replace [] [v]`. Pop v with `replace [v] []`. Exchange the top pair with `replace [a,b] [b,a]`. The prefix can be verified and replaced atomically. A mismatched prefix or a peek beyond the end rejects the history.

There is no intrinsic height limit. Any application-specific limit must be checked in its transition rules. Reset discards every logical entry, including entries whose values were never read.

[All levels](README.md) · [Lower IR2 to IR1](IR2-lowering.md)
