# IR1 — RAMlets and ordinary KV

**Definition 1. Store.** Fix a set of keys with decidable equality and a set of values. A store assigns one value to each key. In Lean, `KV.Map Key Value` is the function type `Key → Value`. A RAMlet is the special case where the keys are natural numbers and all cells initially hold the same value.

**Definition 2. History.** A history is a finite ordered list of reads and writes. It takes an initial map to a final map if there is a sequence of intermediate maps, one at each boundary between operations, satisfying the following rules. The empty history leaves the map unchanged. This is the meaning of `Run KV.step`.

| [Operation](../ZoltraakEVM/ZkEvm/Store.lean#L10-L24) | Valid when | Next map |
|---|---|---|
| `read key reply` | The value at `key` equals `reply` | Unchanged |
| `write key value` | Always | Set `key` to `value`, preserving all other keys |

For a read following a write to the same key, the reply must equal the written value until another write changes it.

## Program constructors

| [Constructor](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L38) | Meaning |
|---|---|
| `ram zero ops` | Natural-number addresses, every cell initially equal to the supplied default. Accept if replay reaches some final map. |
| `kv start ops stop` | Arbitrary keys with decidable equality. Replay must take the supplied initial map to the supplied final map. |
| `both left right` | Require both checks. The two branches have separate namespaces even if their address and value types coincide. |
| `choose allowed body` | Accept if some private value `advice` satisfies `allowed advice` and the program `body advice` accepts. This lets several checks share a single witness. |

Each RAMlet or KV leaf represents one resource. Addresses within a leaf need no extra resource selector. The surrounding product distinguishes leaves. A range access requires multiple requests. There is no built-in byte width, key ordering, allocation operation or commitment scheme.

[All levels](README.md) · [Lower IR1 to IR0](IR1_lowering.md)
