# Legacy word DSL

Enable `legacy-dsl` to compile the word builder, interpreter, witness scheduler
and [integration tests](../../../tests/legacy). Existing imports such as
`rcs::dsl::typed` still work. For new components use [`dsl::build`](../README.md).
If a standalone generated crate depends directly on `zoltraak-witness-runtime`,
enable its `legacy-dsl` feature to use `NativeHost` and the word scheduler.

```sh
cargo test --locked --features legacy-dsl --test dsl2
cargo test --locked --features legacy-dsl --all-targets
```

The [XMSS and aggregation harnesses](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/README.md#single-layer-xmss-aggregation-benchmark)
live at revision `e59d6e0`. Enabling the feature here restores the DSL only.

The DSL builds a component’s proof relation, its left and right permutation
tuples, and the witness computation that fills its committed frame. The
bundled backend uses 64-bit words, little-endian bit indices, and two words
per extension-field element.

## Build and execute a component

This example defines a component that extracts the low bit of a word and an
entrypoint that calls it. See the [integration tests](../../../tests/legacy/dsl2.rs)
for runnable examples.

```rust
use rcs::dsl::typed::{ComponentBuilder, Config, component};
use rcs::{component_registry, id};

#[component(inputs = 1)]
fn low_bit<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
    let [input] = b.input_words();
    let [mask] = b.constant_words([1]);
    let [result] = b.and_words([&input], [&mask]);
    b.receive(&[result]);
}

#[component(inputs = 1)]
fn entry<'scope>(b: &mut impl ComponentBuilder<'scope, 64, Config>) {
    let args = b.input_words::<1>();
    let result = b.call::<1>(&id!(low_bit), &args);
    b.receive(&result);
}

component_registry!(COMPONENTS: [
    entry,
    low_bit,
]);

fn main() -> rcs::Result<()> {
    let program = COMPONENTS.target(entry::ID).compile(false, vec![])?;
    let run = program.run(program.source.entry, &[5], |_, _, _, _| {
        panic!("unexpected named advice")
    })?;
    assert_eq!(run.outputs, vec![1]);

    let rust = program.rust_witness(0, &COMPONENTS.names::<2>())?;
    assert!(rust.contains("witness_low_bit"));
    Ok(())
}
```

`inputs = 1` declares one packed input word. For a callable component, these
are the words in the caller’s argument slice, in order. The target ID,
results, and advice are separate. In this backend, `input_fields::<1>()`
consumes two words and `input_bits::<1>()` consumes one word and constrains it
to a bit. The builder consumes inputs in the order they are declared.

A component can take just its typed builder. If its constraints depend on
build-time configuration, declare that parameter before the builder.
The macro generates the `Component` implementation and
exposes the symbolic identity as `foo::ID`. Cell handles belong to the
component that created them. Pass those handles and the builder to ordinary
Rust helpers, and use calls or ports to pass values between components.

The [`ComponentBuilder` trait](typed.rs) lists the operations. `xor_words`,
`add_words32`, and `assert_words_unsigned` work on packed words. Use
`word_bit` or `word2bits` for bit constraints, and `pack_bits` or `bits2word`
to assemble bits into words. Use `words2field` and `field2words` for the
packed field representation, and `mul_fields` or the affine field methods
for field constraints. Most of these operations accept fixed-size arrays so
one call can operate on several cells.

## Calls and ports

- `b.call::<N>(&target, &args)` requests a callee with `N` result words and
  records the call tuple on the left. XMSS’s local `invoke` helper wraps this
  method.
- `b.assert_call(&target, &args, &expected)` schedules the call and puts
  `expected` in the left tuple. The callee's right tuple binds the actual
  outputs to those words through the permutation argument.
- `b.receive(&outputs)` declares the component’s outputs and adds the matching
  incoming call tuple. `b.return_words(&outputs)` declares outputs for a
  component that supplies its own permutation ports.
- `send_tagged` adds a left tuple and `receive_tagged` adds a right tuple.
  Both sides must agree on the tag, field order, and shape. Use `affine_words`
  with `left_mat` and `right_mat` when you need to supply the tuple directly.

The earlier programs include [the XMSS call helpers](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/src/programs/xmss_dsl/circuit.rs)
and [the recursive partition](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/src/programs/aggregate/partition.rs).

## Bundle and link components

Keep ordinary Rust helpers unannotated. Several registered functions can
call the same helper while retaining their own identities. The compiler
uses the generated `Component` implementation as its typed build contract.

A native component can declare `#[component(inputs = N)]` on a constructor
that returns a `NativeDefinition`. The declared input width must match the
native argument projection. See the
[Keccak-f registration](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/src/programs/xmss_dsl/circuit.rs).

## Supply witness code

Choose the witness interface based on where the value comes from.

| Interface | Use it for |
| --- | --- |
| `witness_advice!` and `static_advice` | A fixed-arity Rust computation on wire values. The function body is emitted into the witness module and called directly by compiled kernels. Paths in its body must resolve from that module. |
| `advice_words::<N>("site", &args)` | Values from the application, such as a signature’s private data. The generated kernel asks the host’s `NativeHost::advice` for exactly `N` words. See the [XMSS host](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/src/programs/xmss_dsl/witness.rs). |
| `NativeDefinition::from_relation` and `native_witness!` | A component with a prebuilt relation, an input and output projection, and a Rust function that returns its frame. See [Keccak-f](https://github.com/morgana-proofs/zoltraak/blob/e59d6e0d543e4297fb1c8d5761cc69977ec0f7e1/src/programs/xmss_dsl/circuit.rs). |

For example, define a compiled advice function at module scope.

```rust
rcs::witness_advice! {
    fn low_bit_advice(input: [u64; 1]) -> [u64; 1] {
        [input[0] & 1]
    }
}
```

Inside the component, bind its result to the constrained computation.

```rust
let [advised] = b.static_advice(low_bit_advice, [&input]);
let [mask] = b.constant_words([1]);
let [expected] = b.and_words([&input], [&mask]);
b.assert_words_equal(&[advised], &[expected]);
```

Advice supplies values to the witness computation. Add constraints for every
property the proof needs to enforce about them. Tagged tuples can bind
application data to the rest of the program.

Generated runners use [`NativeHost`](../../../witness-runtime/src/legacy/mod.rs) for
named advice, calls outside the emitted group, and frame collection. A
frame contains committed words in the layout selected by the relation and
ports. Intermediate witness registers stay internal to the computation.
You can inspect dependencies with `program.witness_graph(id)`. The interpreter
can run components with named host advice. Components that use `static_advice`
require the compiled witness code.
