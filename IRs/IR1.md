# IR1 — RAMlets and ordinary KV

## Store

Fix a set of keys with decidable equality and a set of values. A store assigns one value to each key. In Lean, `KV.Map Key Value` is the function type `Key → Value`.

## RAMlet

A RAMlet is a [store](#store) where the keys are natural numbers and all cells initially hold the same value.

## History

A history is a finite ordered list of reads, writes and exchanges. It takes an initial [store](#store) to a final store if there is a sequence of intermediate stores, one at each boundary between operations, satisfying the following rules. The empty history leaves the store unchanged. This is the meaning of `Run KV.step`.

| [Operation](../ZoltraakEVM/ZkEvm/Store.lean#L11-L26) | Valid when | Next store |
|---|---|---|
| `read key reply` | The value at `key` equals `reply` | Unchanged |
| `write key value` | Always | Set `key` to `value`, preserving all other keys |
| `exchange key expected replacement` | The value at `key` equals `expected` | Set `key` to `replacement`, preserving all other keys |

A read returns the latest value installed by a write or exchange, or the initial value if there has been neither.

## Resource program

A resource program specifies checks on [histories](#history). It consists of [leaves](#leaf), [products](#product) and [choices](#choice).

### Leaf

A leaf is a single resource check, such as a [RAMlet](#ramlet) check. Each leaf has its own identity determined by its position in the [resource program](#resource-program).

### Product

A product requires both of its [resource programs](#resource-program) to accept. Each has a distinct position in the product.

### Choice

A choice binds one private value satisfying a predicate. The [resource program](#resource-program) can share that value across several checks.

### Program constructors

| [Constructor](../ZoltraakEVM/ZkEvm/IR/Levels.lean#L14-L38) | Meaning |
|---|---|
| `ram zero ops` | Natural-number addresses, every cell initially equal to the supplied default. Accept if replay reaches some final store. |
| `kv start ops stop` | Arbitrary keys with decidable equality. Replay must take the supplied initial store to the supplied final store. |
| `both left right` | Require both checks. The two branches have separate namespaces even if their address and value types coincide. |
| `choose allowed body` | Accept if some private value `advice` satisfies `allowed advice` and the program `body advice` accepts. This lets several checks share a single witness. |

A range access requires multiple requests. There is no built-in byte width, key ordering, allocation operation or commitment scheme.

[All levels](README.md) · [Lower IR1 to IR0](IR1-lowering.md)
