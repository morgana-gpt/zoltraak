# WG1 · sequential tasklets

A component author writes one Rust constructor. [Replay](../../src/dsl/build/dag.rs#L62 "replay") supplies a prefix of choices and answers each new decision with false. After a return, flip the last false to true and discard the suffix. The [test component](../../tests/dag.rs) therefore visits FF, FT and T. The constructor runs three times at build time. Its stateful advice only runs during execution.

```text
  observe(x) → shared, local
  decide(hint)
      F → observe(local) → branch(bit)
                               F → return x
                               T → return echo(x)
      T → constrain shared = x → return shared
```

## What runs once

[WG1](../../src/dsl/build/sequential.rs#L272 "BuiltProgram::emit_family") emits one visitor per dispatch entry. A tasklet runs stateful sites up to the next decision. The emitter checks that replays of a common prefix generate identical code. Rust locals stay in scope in both arms. Pure dependencies are emitted on demand. A synchronous child returns before the next effect. A worker issued through [SpawnExt](../../witness-runtime/src/discovery.rs#L209 "SpawnExt") runs in FIFO order after the current root, with no reply.

`decide` selects code using one bit. `branch` also constrains the bit to the selected direction. Every leaf carries the entire path's constraints. The selected record identifies that leaf's WG2 writer and relation. An explicit loop records one row per iteration, then repeats with new inputs or calls its exit.

## Frame layout

[Planning](../../src/dsl/build/execution.rs#L149 "BuiltProgram::plan_frames") starts from WG2 witness and image writes and follows pure dependencies backwards. An input or effect result gets a slot if any writer below its definition needs it. Siblings start from the same prefix length. WG1 reserves the maximum frame once and [records](../../src/dsl/build/sequential.rs#L404 "emit_leaf") only the selected length. Each slot takes a whole number of 64-bit words.

In the test, the shared prefix saves `bit`, `x` and `shared`. Neither `hint` nor `local` reaches WG2. Only FT needs a fourth word for the synchronous result. The child has its own record.

The registry preserves one physical index per entry, then appends the extra paths. With `select = 4` and `echo = 7` the physical indices are 0 for FF, 1 for echo, 2 for FT and 3 for T. Call tuples retain the dispatch IDs. The fixed Keccak and BitZ ports retain their dense indices.
