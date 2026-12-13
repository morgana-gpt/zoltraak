# IR1 — RAMlets and ordinary KV

IR1 checks a history of accesses to a single map or a combination of such checks. An access carries its value with it, including the claimed reply to a read. Operations run from left to right.

| [Operation](../ZoltraakEVM/ZkEvm/Store.lean#L10-L24) | Valid when | Next map |
|---|---|---|
| `read k v` | The current value at k equals v | Unchanged |
| `write k v` | Always | Set k to v, preserving all other keys |

For a read following a write to the same key, the reply must equal the written value until another write changes it.

## Program constructors

| [Constructor](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L38) | Meaning |
|---|---|
| `ram zero ops` | Natural-number addresses, every cell initially equal to the supplied default. Accept if replay reaches some final map. |
| `kv start ops stop` | Arbitrary keys with decidable equality. Replay must take the supplied initial map to the supplied final map. |
| `both a b` | Require both checks. The two branches have separate namespaces even if their address and value types coincide. |
| `choose ok body` | Accept if some private value x satisfies `ok x` and the program `body x` accepts. This lets several checks share a single witness. |

Each RAMlet or KV leaf represents one resource. Addresses within a leaf need no extra resource selector. The surrounding product distinguishes leaves. A range access requires multiple requests. There is no built-in byte width, key ordering, allocation operation or commitment scheme.

[All levels](README.md) · [Lower IR1 to IR0](IR1-lowering.md)
