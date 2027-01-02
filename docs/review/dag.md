# Branching components and EVM instructions

`build` replays deterministic Rust constructors in false-first DFS order.
Each complete path gets its own constraints and WG2 writer. WG1 executes
the shared prefix once and chooses the path at runtime. See the [compiler
walkthrough](wg1.md) and [executable example](../../tests/dag.rs).

## Component authors

Use `#[component]`, `component_registry!` and the existing call convention.
Import `rcs::dsl::build::Dag`. Each run of the constructor builds one complete
path from the incoming call through its return. A decision adds no call tuple.

| Operation | Contract |
| --- | --- |
| `b.decide(hint)` | One bit, `impl Into<Val>`. Choose a WG1 path. Each path must prove its own applicability. Overlap is allowed. |
| `b.branch(bit)` | One affine bit. Choose a path and constrain the bit to 1 on the true path and 0 on the false path. Use this for semantic conditions. |

Use normal Rust locals, helpers and early returns. Keep constructors deterministic
when replayed. Both branches may use earlier results. Each stateful effect runs
once on the selected path in source order. A decision waits for its condition.
No later effect may cross it, even when that effect has no arguments or results.
Loops in the builder still unroll. Independent decisions in a loop can create
exponentially many paths. Use `select` for a choice of data with fixed structure.

Keep `wtns_return` and `unconstr_return` widths and order consistent across paths.
Calling another component creates a separate invocation. An inline helper's
decisions belong to its caller. See [the three paths of maybe_swap](../../tests/dag.rs).

Even paths with identical constraints get separate relations and WG2 writers.
To route several dispatch IDs to one constructor, register them as aliases.

## EVM boundary

Read the [opcode guide](../../component-libraries/evm/OPCODES.md) for definitions,
memory access, data views, examples and the review checklist.

[The external fixture](../../component-libraries/evm/tests/opcode.rs) declares
`#[opcode] fn add(mut ctx: Context) -> Handoff` and one shared AND/OR body.
Register opcode bytes or ranges explicitly. The wrapper receives `HOT_WIDTHS`,
binds the accepted ID to the instruction byte and emits the empty authenticated
return even on early exits.

* Opcode authors own stack and gas preconditions, dynamic costs, opcode
  semantics, jump validity and the reason for any fault. Use `ctx.stack_underflow(n)`,
  `ctx.try_charge(fee)`, `ctx.b.branch(...)` and the existing resource traits.
  Return `ctx.next()`, `ctx.next_at(pc)`, `ctx.exit(outcome)` or `ctx.handoff(id!(name))`.
  Use `ctx.return_bytes(offset, length)` or `ctx.revert(offset, length)` to exit with data.
* The [controller](../../component-libraries/evm/OPCODES.md#call-continuations)
  owns child entry, byte views, rollback, return copying and result pushes.
  Use `ctx.call` or `ctx.create` after proving the opcode-specific rules.
* The runner owns code bounds, authenticated fetch, dispatch, external input,
  code deposit and root settlement. Delegate exits to `ctx.finish_frame`.
  Implement [OpcodeRunner](../../component-libraries/evm/src/opcode.rs)
  on the program configuration. Use `evm::impl_evm_config!(Runner);` for
  the standard call convention. A runner that observes calls can implement
  the hooks directly and delegate to `Evm::accept` and `Evm::call_tuple`.
  See [code loading and dispatch](../../component-libraries/evm/CONTROLLER.md#code-loading-and-dispatch)
  for the `next_at` contract. The fixture's fetch and fault continuations are test stubs.
* The compiler owns frame storage, WG2 writers and physical layouts. Opcode
  bodies use dispatch IDs. Only the selected path produces a record.

## Checking a path

`OPS.target(logic::ID).preview(&Fixture, &[false, false, true])?` selects
sufficient stack, sufficient gas and OR. Supply exactly one answer for each
encountered decision, including those in helpers. Inspect `decisions()`,
witnesses, rows and permutation tuples on the returned `BuiltComponent`.
A preview builds the requested path without running WG1 or checking satisfiability.

```sh
cargo test --locked --no-default-features --test dag
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml --test opcode
```
