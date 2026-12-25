# Branching components and EVM instructions

The frontend supports **building one path at a time**. The backend still needs
WG1 control flow, conformation matching and WG2 generator selection. Keep
branching components in a separate registry during development. The existing
program builder rejects decisions and sharing requests.

## Component authors

Use `#[component]`, `component_registry!` and the existing call convention.
Import `rcs::dsl::build::Dag`. Each run of the constructor builds one complete
path from the incoming call through its return. A decision adds no call tuple.

| Operation | Contract |
| --- | --- |
| `b.decide(hint)` | One bit, `impl Into<Val>`. Choose a WG1 path. Each path must prove its own applicability. Overlap is allowed. |
| `b.branch(bit)` | One affine bit. Choose a path and constrain the bit to 1 on the true path and 0 on the false path. Use this for semantic conditions. |
| `b.share_as(NAME)` | Request a checked match for the entire path, including the prefix. At most one request per path. Unmarked paths have their own relation. |

Use normal Rust locals, helpers and early returns. Keep constructors deterministic
when replayed. Both branches may use earlier results. Each stateful effect runs
once on the selected path in source order. A decision waits for its condition.
No later effect may cross it, even when that effect has no arguments or results.
Loops in the builder still unroll. Independent decisions in a loop can create
exponentially many paths. Use `select` for a choice of data with fixed structure.

Keep `wtns_return` and `unconstr_return` widths and order consistent across paths.
Calling another component creates a separate invocation. An inline helper's
decisions belong to its caller. See [the three paths of maybe_swap](../../tests/dag.rs).

## Sharing a relation

Declare one key and import it into all participating bodies. The key identifies
a proposed prover relation independently of dispatch IDs and WG2 record formats.
An existing component can opt in by marking its own path with the same key.

| Declaration | Matching contract for the backend |
| --- | --- |
| `conformation!(pub SAME);` | **Prefer this whenever possible.** Match both sides in logical allocation order. |
| `conformation!(pub SAME, Witnesses);` | Fixed targets. Match whole witnesses by width and ordered columns of the affine maps. |
| `conformation!(pub SAME, Targets);` | Fixed witnesses. Match complete gate rows or tuples by their ordered affine expressions. |

The backend must check exact equality after mapping, including constants,
widths, gate kind, A/B/C roles, tuple side, multiplicity, tags, field order
and the incoming receipt. A hash can find candidates. Any failed check must
reject the requested sharing. Preserve bit order within every allocation.
There is no simultaneous inference of both permutations or graph refinement.
Sharing cannot silently widen the accepted opcode set. Use registry aliases
for a body serving several opcodes.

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
  on the program configuration. Delegate the call convention to `Evm::accept`
  and `Evm::call_tuple`. See [code loading and dispatch](../../component-libraries/evm/CONTROLLER.md#code-loading-and-dispatch)
  for the `next_at` contract. The fixture's fetch and fault continuations are test stubs.
* Backend work owns frame storage, suspension, tasklet replacement, WG2 writers
  and physical layout. WG1 can initially reserve the largest frame in a family.
  Each selected path identifies a generator. Several generators with different
  records can write the same verified physical relation. Opcode bodies never
  name frame offsets, writer indices, scheduler ports or physical component IDs.

## Checking a path

`OPS.target(logic::ID).preview(&Fixture, &[false, false, true])?` selects
sufficient stack, sufficient gas and OR. Supply exactly one answer for each
encountered decision, including those in helpers. Inspect `decisions()`,
`conformation()`, witnesses, rows and permutation tuples on the returned
`BuiltComponent`. The answers choose code to build. A preview neither executes
WG1 nor establishes that a path is satisfiable or matches another relation.

```sh
cargo test --locked --no-default-features --test dag
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml --test opcode
```
