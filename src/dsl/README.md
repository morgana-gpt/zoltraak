# Writing programs with `dsl::build`

Build the components and their witness generators from the same affine program.

For branching components, see the [DAG interface and path previews](../../docs/review/dag.md).

## Standalone witness generation

Widths are bit counts. Native `U<N>` values, inputs, advice and witness slots
support every width from 1 to 65,536 bits. For example,
`#[component(unconstr_inputs = [64, 16, 1])]` declares a word, a 16-bit value and a bit.
`b.apply(split, (x, k))` returns the low `k` bits and the remaining high
bits, in that order. The builder checks `0 < k < x.bits()`. To halve an
even-width value, pass `x.bits() / 2`. Shift amounts count bits.
`b.apply(join, (lo, hi))` places `lo` in the least significant bits and
`hi` above it. The result width is the sum of the two logical widths.

### Fixed-width arithmetic

Use `AffineU<N>` for a handle whose width is part of a helper or struct's
contract. Convert a dynamically sized input once with `b.typed::<N>(wire)`.
The builder checks the width and component owner. Use `.untyped()` at
boundaries such as a tuple containing lanes of different widths.

```rust
use rcs::dsl::build::{AffineU, Builder, Config};

fn end_offset(
    b: &mut Builder<impl Config>,
    offset: AffineU<32>,
    len: AffineU<16>,
) -> (AffineU<32>, AffineU<1>) {
    let len = len.zero_extend(b);
    offset.overflowing_add(b, len)
}
```

The flag is the carry. Use `checked_add` when overflow must make the row
unsatisfiable. Similarly, `x.checked_narrow::<16>(b)` proves that discarded
bits are zero, while `x.low::<16>(b)` simply discards them. A typed
`flag.select(b, yes, no)` accepts a one-bit flag and two equally wide arms.
The methods use the same operations as their dynamic equivalents.

### Named call arguments

Derive `Lanes` on a record to keep a component's signature, argument
order and decoding together. The record can contain nested records and
fixed-size arrays. Fields are flattened in declaration order with no
padding. Changing the field order changes the call layout.

```rust
use rcs::dsl::build::{AffineU, Builder, Lanes, component};

#[derive(Lanes)]
struct Window {
    offset: AffineU<32>,
    length: AffineU<16>,
}

#[component(wtns_inputs = Window::widths())]
fn end(b: &mut Builder) {
    let window: Window = b.input_lanes(0);
    let length = window.length.zero_extend(b);
    let end = window.offset.checked_add(b, length);
    b.wtns_return([end.untyped()]);
}
```

Call this component with
`let end: AffineU<32> = b.call_sync_record(id!(end), window);`.
The result type specifies the reply widths. Use `()` for an empty result
or `b.wtns_return(result.into_lanes())` to return a record. The receiver's
`input_lanes` offset counts authenticated lanes. A record cannot reach
past them into executor-only inputs. The builder checks each lane's width
and preserves the original handles.

For executor-only arguments, `#[component(unconstr_inputs = Window::widths())]`
and `let window: Window = b.bind_private_inputs(0);` use a separate offset
starting at the first private lane. This applies `to_wtns` to every field.
The component still has to constrain the values. Bind an optional record
inside the branch that consumes it to avoid adding unused witness lanes.
Size the executor buffer with `Window::INPUT_WORDS`. It holds two u64
words because each input lane starts on a word boundary.

Use `AffineU<{ Window::BITS }>` for an exact-width packed window. Here
`Window::BITS` is 48 and `Window::COUNT` is 2. A wider destination is also
valid. For example, `let word: AffineU<64> = b.pack_lanes(window);`
puts the offset in bits 0–31 and the length in bits 32–47, then clears
bits 48–63. Decode with `let window: Window = b.unpack_lanes(word);`.
The decoder constrains those high bits to zero. Packing into fewer than
48 bits fails at build time. An exact-width round trip uses only affine
joins and splits.

### Running a generated example

From the repository root, generate WG1 and WG2 for the RAM example and run it.

```sh
cargo xtask codegen ram
cargo run --locked --manifest-path examples/ram/Cargo.toml
```

Each program has its own generated crates under `.local/`. Run
`cargo xtask codegen` without a name to regenerate every program, including
the full EVM block runner.
[XMSS](../../examples/xmss/src/main.rs) also proves and verifies.

```sh
cargo xtask codegen ram
cargo run --release --locked --manifest-path examples/ram/Cargo.toml --features no-alloc -- 4
cargo xtask codegen left_shift
cargo run --release --locked --manifest-path examples/left_shift/Cargo.toml -- 1 --bench
cargo xtask codegen arithmetic
cargo test --locked --manifest-path examples/arithmetic/Cargo.toml
```

The first argument sets the thread count. For examples using the shared
harness, add `--bench` to measure the whole trace, including WG1, allocation,
WG2 and cleanup. That harness warms up once and reports the mean and sample
standard deviation of ten batches.
These small fixtures include worker startup costs and generate no proof.

### Incremental release builds on Linux

From the repository root, use the pinned nightly toolchain with its bundled LLD.

```sh
cargo xtask inc-build xmss
cargo xtask inc-build xmss --regenerate -- --timings
cargo xtask inc-build recursion -- --features tracing-subscriber
```

The first command generates missing DSL packages and builds the release binary.
It also regenerates if the example lockfile or any file listed by a generated
package is missing. Otherwise it reuses the generated sources without checking
whether the DSL changed. **Pass `--regenerate` after editing components, the
registry, layouts or the generator.** Pass Cargo build arguments after `--`.

The command runs `cargo build --release --locked` with incremental compilation
and ThinLTO. For the final binary, xtask asks LLD to cache optimized objects
under `target/thinlto-cache/`. Set `CARGO_TARGET_DIR` to relocate the build
and cache together. The wrapper and profile overrides apply only to this
command. Ordinary release builds keep their existing configuration.

### Prepared V-SPARK keys

XMSS and EVM block can move key preparation to WGC. Use the same generated
tree for both runs when comparing startup. Omitting the Cargo feature uses
runtime key construction, even when the files are available.

```sh
cargo xtask codegen xmss --generated-vspark
cargo run --release --locked --manifest-path examples/xmss/Cargo.toml --features generated-vspark --example key_cost
cargo test --release --locked --manifest-path examples/xmss/Cargo.toml --features generated-vspark --test verify known_answer
```

The setup benchmark constructs a fresh WG2-only key on each side and reports
microseconds and artifact sizes. Trial zero is a warmup. The known-answer test
compares proof bytes and verifies each proof with the other key.

For EVM block, generate once, then compare the same fixtures and worker count
with `--features timings` and `--features timings,generated-vspark`.

```sh
cargo xtask codegen evm_block --generated-vspark
cargo build --release --locked --manifest-path examples/evm_block/Cargo.toml --features timings,generated-vspark --example prove_cost
cargo build --release --locked --manifest-path examples/evm_block/Cargo.toml --features generated-vspark --example verify_cost
```

`Key::new()` selects runtime construction or loading. The EVM benchmarks
report `key_build_ms` or `key_load_ms` before the proof loop. The timings
feature reads matrix statistics from the selected key. XMSS uses
`wg2_protocol()` for the benchmark and retains `protocol(profile)` for
comparisons requiring expanded tensor entries.

The generated package embeds `verifier.key` with the layout, root paths,
statistics and opening plans. Proving also embeds `prover.key` with the
projected products, equality-weighted image plans and channel counts.
Use these keys only with complete WG2 images and the default profile.
Treat both files as trusted build outputs. Version checks and matching
program IDs cannot authenticate executable plans from an untrusted source.

Running plain codegen for these programs removes the prepared files and
leaves a minimal optional package for Cargo dependency resolution.
`cargo xtask inc-build xmss -- --features generated-vspark` generates missing
keys automatically. Use `--regenerate` after changes to the program or plans.

### Measuring witness generation overhead

After codegen, run the single-threaded comparison against handwritten Rust.

```sh
for example in left_shift ram arithmetic; do
    cargo bench --locked --manifest-path "examples/$example/Cargo.toml" --bench overhead
done
```

Each example in that loop has a `baseline.rs` that implements the native calculation, direct
construction of the same WG1 records and a writer for its exact trace
layout. The [shared benchmark](../../examples/common/overhead.rs) checks
outputs, records and every word of each image before timing. It reports
nanoseconds per trace across ten paired batches after warmup. The main
table ends with the mean and sample deviation of the paired differences.
The shift benchmark also times a trace producing both shifts and both
rotations of a 64-bit word with a shared six-bit count.
The arithmetic benchmark includes separate traces for GF64 multiplication
and 21-, 64- and 65-bit integer multiplication. For each additional trace,
native and WG1 produce identical
records and outputs. WG2 writes the witness and all images.

Append `--features no-alloc` to count calls to the Rust allocator for
a single trace and check that the writer allocates nothing. The count
includes reallocations. WG1 returns a fixed-size output array by value. Use the default build for timing so the allocator
instrumentation stays out of the timed loops.

- Native, native with records, WG1 and end-to-end release each trace
  immediately. The native paths skip scheduling.
- Allocation includes planning and buffer preparation. Both writers use
  batches of 64 prepared destinations. The handwritten writer overwrites
  initialized slices. WG2 consumes its plan, dispatches batches and returns
  owned images. The difference includes that bookkeeping. Image cleanup
  occurs outside both writer timers.
- End-to-end runs the generated phases together, including cleanup. Treat
  the isolated phases as separate experiments. They have different memory
  lifetimes and their times need not sum to the end-to-end time.

### Example programs

- The [branching example](../../tests/dag.rs) executes a private decision, a constrained branch and a synchronous call.
- [RAM](../../examples/ram/program/src/lib.rs) updates address 1 from 20 to
  30 to 40. The entry component fixes both memory boundaries. Stateful
  advice records the previous timestamp and gap for each access. The
  [trace test](../../examples/ram/tests/trace.rs) compares the call and
  memory tuples in one permutation using their declared field widths.
- [Left shift](../../examples/left_shift/program/src/lib.rs) shifts
  `0x0123456789abcdef` by 13. WG1 computes the result with a native shift
  in pure advice. WG2 also computes the mask. The component constrains the
  mask bits and checks that the cleared input times the shift factor equals
  the zero-extended result.
- [Arithmetic](../../examples/arithmetic/program/src/lib.rs) adds two 64-bit
  words and a carry bit. Its other components exercise small and multiword
  operands, including a 129-bit value with a partial final limb.

The [runner](../../examples/ram/main.rs) passes `witness::generate` to the
[harness](../../examples/common/harness.rs). The harness runs discovery, allocates the final buffers and calls the
generated WG2 writer. It prints the witness length, discovery records and
outputs. It has no dependency on the concrete program state.

`cargo xtask --help` lists programs discovered under
`examples/<name>/program/Cargo.toml`. Name the package `<name>-program`.
With no name, `cargo xtask codegen` processes all programs in sorted order.
For a single program, `cargo xtask codegen <name>` builds the
[shared driver](../../xtask/src/codegen.rs) against that program alone.
The [launcher](../../xtask/src/main.rs) reuses stable staging projects in
`.local/.stage-<name>-<kind>`. After affine extraction the driver checks the
matrix, WG1, WG2 and any static V-SPARK map libraries with `cargo check --lib`. Once all
checks succeed it publishes the five package trees under `.local/`.
The downstream build performs machine code generation and linking.

Each generated code tree has a parent Cargo package for dispatch or shared tables and one
path dependency per component (per helper for affine kernels). For example,
`.local/xmss-wg2-witness/wg2_program__chains/src/lib.rs` contains the writers
for all paths of `program::chains`. Branch names follow decision paths.
Registry order and protocol IDs remain in the parent dispatch tables.
A component that uses an affine kernel depends directly on that helper.
Changing a shared program library still invalidates its Cargo dependents.

Codegen expands `examples/<name>/Cargo.lock.in` into the ignored
`Cargo.lock` by adding local path packages. Update the template when changing
dependencies. All Cargo commands run with `--locked`, including dependency
discovery.

Each project tracks generated files in `.generated-files`. Unchanged files
keep their timestamps. A file removed from the generator output is deleted
only if the previous manifest listed it. This applies to both staging and
publication. A failed validation leaves published crates untouched. Each
file is replaced individually during publication.

Programs with the same dependencies share [checked-in lockfiles](../../xtask/locks).
The EVM examples use the `evm_block` set, recursion uses `recursion`, and
ordinary DSL examples use `ram`. Only the local program and driver names
change between examples in a set. When adding a new dependency graph,
provide matching stage templates and select them in the launcher.
Cargo rejects a mismatch before compiling the affected stage.

The [program crate](../../examples/ram/program/src/lib.rs) is shared by
`xtask` and WG1. It builds independently of generated code. Both use one
entrypoint, `program::Target`. Export a type implementing the
[`Program` trait](build/program.rs) from `lib.rs`.

See the [RAM target](../../examples/ram/program/src/lib.rs) for a complete implementation.

The driver calls `Target::build()` to get the linked relations and layouts.
It passes the same target’s configuration type to `emit_wg1::<P::Config>()`.
The generated width checks use the configuration constants directly.
WG1 initializes `State` with `Default` and reads the root inputs through
`AsRef<[u64]>`, so an array or a vector works. Advice and affine helpers
called across crate boundaries must remain accessible at their definition
paths.

Code generation writes the resolved `COMPONENT_IDS` table and visit functions
to `.local/<name>-wg1-witness`. Each `generate()` starts fresh. To reuse application
data across runs, pass your own program state.

```rust,ignore
let (records, outputs) = witness::wg1(&mut state, inputs);
```

The root takes inputs as `&[u64; N]` and returns `(Vec<Instance>, [u64; M])`.
Outputs are zeroed local arrays returned by value, with no output heap allocation.
Tasklet intermediates are local variables and arrays, with no shared scratch storage. Each run gets
fresh discovery records. For a single component test, `witness::wg1_at::<M>(&mut state, index,
inputs)` takes an input slice and checks input and output lengths at the selected registry index. Both entry
points use the same call implementation for nested calls.

## Component inputs and returns

```rust
#[component(wtns_inputs = [64], unconstr_inputs = [32])]
fn echo(b: &mut Builder) {
    let x = b.wtns_input(0);
    let hint = b.unconstr_input(0);
    b.wtns_return([x]);
    b.unconstr_return([hint]);
}
```

Each group starts at index zero. WG1 takes the witness arguments first and
the executor-only arguments second. It returns results in the same group
order, regardless of the order of the return methods. Each lane occupies
its own little-endian sequence of whole words.

Declaring `wtns_inputs` opts into an incoming call. All these inputs get
witness slots and participate in the right tuple, even unused arguments.
Call `wtns_return` once with affine results, using `wtns_return([])` for
no results. A component with `wtns_inputs = []` still receives a call.
An entrypoint can match its right tuple with a public left tuple.
`Program::Inputs` supplies WG1 data only. The application must put the
intended public values into `Statement.left` or `Statement.right`.

Omit `wtns_inputs` for custom communication. A bare `#[component]` takes
no inputs. Such components can still make outgoing calls. The
`unconstr_input` accessor returns a `Val`. Calling `to_wtns` on it gives it
a witness slot without adding it to the call tuple. The program supplies
any constraints needed to validate that value. Use `unconstr_return` for
executor results that stay outside the tuple.

## Synchronous calls

For a bounded call tree, use `call_sync` with an affine component ID,
affine arguments and the result widths in bits. It executes the child
immediately and constrains both sides with the program's `CallConvention`.
The default tuple is the concatenation of arguments, results, target ID
and an eight-bit 1. Each tuple keeps its declared order.

```rust,ignore
let [digest] = b.call_sync(id!(short_hash), &[pp, addr, payload], [128]);
```

A target can also be a computed expression. In
[XMSS](../../examples/xmss/program/src/lib.rs), four chain components
have pinned IDs 0 through 3. A zero-extended two-bit digit selects the
target and appears in the constrained tuple. WG1 checks lane widths
against the selected component. Each target must have one agreed tuple
encoding across the program.

WG1 executes each component as an ordinary Rust visitor. The caller records
its saved inputs and advice after a synchronous child returns. A tail call
records the current instance before transferring control. Keep synchronous
nesting bounded by the Rust stack. Parallelize independent roots in the application.

`invoke_sync` supplies only the execution effect. Its arguments and results
are `Val`s. Use it for custom protocols where you supply the constraints
separately. When mixing witness and executor lanes in one child, pass
both groups in WG1 order and bind the witness group with `constrain_call`.

### Generating witnesses for independent roots

For a synchronous program, `wg1::wg1` returns a flat `Vec<Instance>` in
call completion order. If only the per-component order matters, append
directly to `wg2::Records` with `wg1_into`. Each producer owns a group
and can append several roots to it.

```rust,ignore
let mut groups = [wg2::Records::default()];
let outputs = wg1::wg1_into(&mut state, &inputs, &mut groups[0]);
let witness = wg2::write_groups(&groups, None, |jobs| {
    for job in jobs {
        job.run();
    }
});
```

WG2 lays out each component in group order, then in call completion
order within each group. A job writes one nonempty component of one
group. Run each job once, in any order, before the callback returns.
[XMSS](../../examples/xmss/src/lib.rs) distributes both phases over
the application's worker pool. For the next batch, `groups[0].clear()`
retains record capacity and passing `Some(previous_witness)` to
`write_groups` reuses each image whose word count still matches.
Every call runs again and every output word is overwritten.

### Post-test loops

A loop is a component. Its authenticated arguments hold the context for
one iteration. End the body with `finish_loop(again, next, (target, args))`
in place of `wtns_return([])`. The body runs once before testing `again`.

- If `again` is one, execute the same component with `next`. Its lane count and
  widths must match the context exactly.
- If `again` is zero, call `target` once with `args`. This call can have a different
  arity and different widths. Both paths pass values forward as arguments
  and have no return lanes.

For example, start the following component with a 16-bit word and a
five-bit count of zero. It counts trailing ones and passes the count to
`done`. Even an all-ones input reaches a zero low bit after 16 shifts.

```rust,ignore
use rcs::dsl::build::{helpers::checked_add, primitives::{shift_down, split}, *};

#[component(wtns_inputs = [16, 5])]
fn step(b: &mut Builder) {
    let x = b.wtns_input(0);
    let count = b.wtns_input(1);
    let (again, _) = b.apply(split, (x, 1));
    let shifted = b.apply(shift_down, (x, 1));
    let one = b.constant(5, &[1]);
    let next = checked_add(b, count, one);
    b.finish_loop(again, &[shifted, next], (id!(done), &[count]));
}

#[component(wtns_inputs = [5])]
fn done(b: &mut Builder) {
    b.wtns_return([]);
}
```

WG1 records each step and reuses the same stack frame for the next iteration.
The exit goes through the ordinary dispatcher with its native argument widths.
Choose a condition that eventually clears. WG1 imposes no iteration limit.

The circuit encodes each complete call according to `CallConvention`, extends
the shorter tuple with high zeros, and selects one outgoing tuple. This
preserves the position of a tag even when it follows a variable-length
payload. A custom convention must distinguish valid calls after padding.
The loop uses one component instance per step. Its context includes any
captured values that the next step needs.

### Returning loops

A protocol can use [`forward_loop`](build/sequential.rs) to pass executor
results from the exit straight to the caller. It takes the same first
three arguments as `finish_loop` and a slice of result widths. The exit
uses `wtns_return([])` and `unconstr_return(values)`. The caller invokes
the loop with `invoke_sync` and authenticates the call with zero results.

For an unconditional tail call, `forward_call(target, args, result_bits)`
forwards the same output buffer and records no local result. The target
can have a different input layout. Use `forward_loop` for repeated steps
to keep the native stack bounded.

**The protocol must bind the answer separately.** The step records only
its own inputs and advice. WG1 streams the steps in execution order and
passes its output buffer to the exit. No step has a witness for the answer.

The [EVM helpers](../../component-libraries/evm/OPCODES.md#calling-a-returning-helper)
bind the answer with a single-use ticket. See the [nested example](../../tests/wg1/loops.rs)
and [generated witness and proof checks](../../tests/wg1/check_loops.rs).
Ordinary non-loop calls can still use `call_sync`.

## Custom components

Register [`custom::keccak`](build/custom.rs) and call
`b.keccak_f(id!(keccak), input)` with a 1,600-bit affine state. The
helper routes discovery by dispatch ID and binds the result to the fixed
tuple `[0, dense_index, input, output]` with a 64-bit tag and index.
Reserve that encoding in the program's communication convention. The dense
index and the dispatch ID can differ when the registry has gaps or aliases.
WG1 calls the permutation synchronously.

The component implements WG1 with stateful advice and `custom_return`.
WG2 copies the 25 output and 25 input lanes into a boundary frame.
Hashcaster2 supplies its own internal witness. The builder rejects extra
DSL witnesses, gates or tuples on this component. Each new kind needs a
frame layout and a corresponding verifier relation. BitZ uses the same header for `custom::mul256`.
Its frame holds the two 256-bit operands followed by the full 512-bit product.

Use [`CustomComponent`](../custom.rs) to inspect a fixed relation without
assuming a frame order. `split_frame` returns the input and output in call
order. `callable(id)` builds the corresponding source component.
`BuiltComponent::satisfies` checks one local row, including either fixed
relation. For a trusted generated witness, use
`built.check_witness(&witness, [left, right])` to check all rows and balance
the permutation tuples with the public sides. This is a fixture diagnostic.
Use `Protocol::verify` to check a proof.

The [XMSS application](../../examples/xmss/src/main.rs) builds its statement
with the checked counts from `witness.counts()?`. Given a `Protocol`, call
`key.pack_wg2(&witness)?` to pack the frames. Pass the resulting header
and words together with `Wg2::borrow(&witness, &writer::TUPLE_BITS)` to
`key.prove_wg2` for RS64. The caller supplies the public tuples and
checks the proof against the expected claims.

## Bit selection

Use `helpers::select(b, flag, yes, no)` for two equal-width values and a
one-bit affine flag. It returns `yes` for one and `no` for zero. Identical
handles, constant flags and pairs of literal values need no product row.
Other selections use one Boolean product per bit.

Use `helpers::conditional_swap(b, flag, x, y)` when both outputs are needed.
A single masked difference updates both words. This keeps the product
cost of a swap between two variable words equal to one selection. See [src/dsl/build/helpers/select.rs:23-74](https://github.com/morgana-gpt/zoltraak/blob/2a58da187c9c4b87fb83b7ecaecf54234e8fbad0/src/dsl/build/helpers/select.rs#L23-L74).

## Unsigned arithmetic

Import [the helpers](build/helpers/mod.rs) as ordinary Rust functions.

```rust,ignore
use rcs::dsl::build::{helpers::*, *};

#[component(unconstr_inputs = [64, 64, 1])]
pub fn add_word(b: &mut Builder) {
    let [x, y, cin] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (sum, cout) = carrying_add(b, x, y, cin);
    b.unconstr_return([sum, cout]);
}
```

Both operands must have the same logical width N. Carry and borrow inputs
and outputs are one bit. The builder checks these widths.

| Addition | Subtraction | Result |
|---|---|---|
| `carrying_add(b, x, y, cin)` | `borrowing_sub(b, x, y, bin)` | Low N bits and the outgoing carry or borrow |
| `overflowing_add(b, x, y)` | `overflowing_sub(b, x, y)` | Same, with zero incoming carry or borrow |
| `wrapping_add(b, x, y)` | `wrapping_sub(b, x, y)` | Low N bits only |
| `checked_add(b, x, y)` | `checked_sub(b, x, y)` | N-bit result with a constraint forbidding overflow or underflow |

Checked operations return an affine value. An out-of-range result makes the
constraints unsatisfiable even if WG1 and WG2 finish normally.

Pure advice supplies N outgoing carry bits. Shifting them left and inserting
`cin` gives the incoming vector `z`. The sum is `x ^ y ^ z`.
`assert_majority(b, x, y, z, outgoing)` checks all carries in one Boolean row
using `(x ^ z) & (y ^ z) == outgoing ^ z`. Use `majority(b, x, y, z)` to
allocate and compute a bitwise majority directly. Subtraction uses
`!(!x + y + bin)`. Checked operations fix the final outgoing bit to zero,
so only N−1 logical witness bits are needed before layout padding.

### Full-width multiplication

Use [`mul`](build/helpers/multiply.rs) for the full unsigned product of two
equal-width operands. The output has twice their width. If another part of
the circuit already supplies that output, use `assert_mul` instead.

```rust,ignore
#[component(unconstr_inputs = [21, 21])]
fn multiply(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let product = mul(b, x, y);
    b.unconstr_return([product]);
}

#[component(unconstr_inputs = [21, 21, 42])]
fn check_product(b: &mut Builder) {
    let [x, y, claimed] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    assert_mul(b, x, y, claimed);
}
```

WG1 computes the requested product directly. WG2 also generates the partial
products and intermediate accumulators. Row i selects x when bit i of y is
set. Adding this row to the previous accumulator gives the next product
bit and twice the next accumulator. The final accumulator must equal the
high half of the product.

For widths 3 through 64 the helper packs the partial products and addition
checks into two N²-bit Boolean rows. At 21 bits, the two 441-bit rows occupy
882 bits in each Boolean image. The example uses 16 witness words including
inputs and 14 words per Boolean image. Other widths use separate rows.
The full product must fit in `U<65536>`. Constraint count grows quadratically.

### GF64 and extension-field embedding

The [GF64 helpers](build/helpers/gf64.rs) take 64-bit affine expressions.
Bit i encodes the coefficient of Xⁱ in the polynomial basis of `rcs::K`.
The modulus is X⁶⁴ + X⁴ + X³ + X + 1. Addition and subtraction are XOR.

```rust,ignore
use rcs::dsl::build::helpers::gf64;

let sum = gf64::add(b, x, y);
let factor = gf64::mul_add_const(b, x, 0x8000_0000_0000_0003, 1);
let product = gf64::mul(b, x, y);
let embedded = gf64::embed(b, product);
```

The scale and offset are `u64` values known at DSL build time.
`mul_const`, `add_const`, and `mul_add_const` are affine and allocate no
witness or constraint rows. The example factor uses the V-SPARK powers
0, 1, and 63 with an affine offset of one.

`gf64::embed(b, x)` places x in the low coefficient of the configured
extension field and sets the high coefficient to zero. The embedding is
affine. For two variable operands, `gf64::mul` allocates one 64-bit product
and constrains the three embedded words in one field multiplication row.
Use `gf64::assert_mul(b, x, y, claimed)` to check an existing 64-bit product
without allocating another word. The [arithmetic example](../../examples/arithmetic/program/src/lib.rs)
shows both forms.

## Shifts, rotations and extensions

Use [variable shifts](build/helpers/shift.rs) when the count is a circuit
value. Its unsigned width can differ from the data width.

```rust,ignore
use rcs::dsl::build::{helpers::*, primitives::*};

let left = shl(b, x, count);
let right = shr(b, x, count);
let rot = rotate_left(b, x, count);
let back = rotate_right(b, rot, count);

// The amount and destination widths below are fixed during DSL build.
let by_four = b.apply(shift_up, (x, 4));
let unsigned = b.apply(zero_ext_high, (x, 128));
let signed = b.apply(sign_ext_high, (x, 128));
```

Both logical shifts fill with zeros and return zero for counts ≥ N.
Rotations reduce the count modulo N, including for non-power-of-two N.
For two 64-bit inputs, `checked_shl64(b, x, count)` instead requires a
count below 64. Discovery panics on an invalid count and the constraints
independently enforce the bound.

WG1 computes the requested result with pure advice. The circuit checks it using
one Boolean selection per active count bit, with the last selection
constraining the advised result. A 64-bit logical shift with six or more
count bits uses the mask and field product from the left-shift example.
Excess count bits are handled separately. For non-power-of-two rotations,
every count bit can contribute, so a narrower count saves work.

Extensions are affine. `zero_ext_high` pads the high end with zeros,
`sign_ext_high` copies the sign bit, and `zero_ext_low` adds zeros at the
low end. The destination width must be at least the source width.

## What crosses the phase boundary

During witness generator compilation (WGC), both generators use one
[execution plan](build/execution.rs) per path. It maps each value to
its producer and dependencies and assigns word offsets to inputs, stateful
advice results and outputs. Either generator can run first.

WG1 follows stateful effects in source order and computes pure prerequisites
on demand. At a fork, the frame keeps any earlier input or stateful result
needed by at least one reachable WG2 writer. WG2 starts at its destinations and
loads only the records those writes need. If both phases need a pure result,
each computes it locally. Calling `b.to_wtns` on that result adds it to the
witness without adding it to the discovery record.

## WG2 and static scheduling

`cargo xtask codegen <name>` builds `.local/<name>-wg2-witness` independently of WG1.
The example imports WG1 as `witness` and WG2 as `writer`.

```rust
let (records, outputs) = witness::generate();
let prepared = writer::allocate(&records, 4, &writer::BalancedStaticScheduler);
let result = writer::write(prepared);
```

`allocate` borrows the records, groups their indices by component and
allocates the final buffers. It calls the scheduler once, validates its
distribution and prepares the workers and their chunk lists. The count
includes the calling thread. With one thread, the caller writes each batch
directly. With more threads, `write` binds the prepared ranges to disjoint
mutable slices, hands each worker its list once and joins all workers before
publishing the result. A worker panic aborts finalization. Dropping an unused
preparation cancels its waiting workers.

The [default scheduler](../../witness-runtime/src/distribution.rs) divides
each component count by the thread count and gives the remainder to
consecutive workers. The next component continues where the previous one
left off. Both per-component counts and total instance counts differ by at
most one between workers. The operating system chooses CPU placement.

Implement `writer::Scheduler` to supply a different distribution. Each row
starts at zero and must sum to the component count. For example, this policy
assigns each component to one worker.

```rust
struct WholeComponents;

impl writer::Scheduler for WholeComponents {
    fn distribute(
        &self,
        components: &[writer::ComponentCount],
        threads: usize,
        distribution: &mut writer::Distribution,
    ) {
        for c in components {
            distribution[c.id][c.id % threads] = c.count;
        }
    }
}
```

Pass `&WholeComponents` to `allocate` in place of `&writer::BalancedStaticScheduler`.
The runtime preserves discovery order within each component for every
distribution. There are no scheduler calls or work stealing during writing.

`write` consumes the preparation. It loads
recorded stateful results and computes pure advice, affine expressions and
products in fixed-size locals. It needs no program state. WGC verifies that
the pieces of each word cover every logical bit exactly once. The generated
kernel masks unused bits and stores each complete word once. Only a successful
run converts the boxed slices to initialized words, without copying.

Inspect `result.images.witness`, `result.images.boolean`, `result.images.field`
and `result.images.permutation`. Use `result.components` for per-component
counts, bases and strides. The [writer tests](../../examples/common/vspark.rs)
show how to compare each image to the exported matrices.

To check for allocations in the full write call, including pure advice and
buffer finalization, run the example in isolation.

```sh
cargo run --locked --manifest-path examples/ram/Cargo.toml --features no-alloc -- 4
```

The optional final argument is the thread count and defaults to one. The
harness reports discovery, preparation and writing times separately.
The [guard](../../examples/common/no_alloc.rs) counts Rust global allocator calls
across the process and checks the count after writing. Direct foreign
allocator calls are outside its coverage.

### Physical layout

`writer::LAYOUTS` gives the strides in words for each physical path.
The two entries in `result.images.permutation` hold the uncompressed left
and right images. The allocator reserves one
contiguous boxed slice per image and one for the witness. For a given
component and buffer, instance `j` starts at `base + j * stride`. Both
values are available in `result.components`. Padding belongs to the instance.

The [runtime](../../witness-runtime/src/allocation.rs) stores only one index
per record for grouping. A batch can be split at an instance boundary using
`split_at`. The kernel adapter can use `take_words::<N>` to borrow the next
fixed-size array from an image. All destination words are `MaybeUninit<u64>`.
Only the generated writer finalizes these destinations.

## State and worker dispatch

Put mutable application state in `Program::State`. Use `#[state_extension]`
for capabilities consumed by generic stateful advice. The [RAM example](../../examples/ram/program/src/lib.rs)
implements `RamAccess` on `Memory`. WG1 forwards calls through the current
execution context. Both `#[advice(ordered)]` and `#[advice(stateful)]` run
in source order, including effect-only sites.

`SpawnExt::spawn(target, inputs)` enqueues a worker that returns no values.
WG1 drains workers in FIFO order after the root returns. A worker can enqueue
its successor. Use `call_sync` for a result needed by the current visitor.
The program still has to authenticate any work issued by advice.

### Persistent references

Suppose `ChannelRef` implements `AdviceValue` for a one-word encoding. The program
chooses how to interpret that key. For example, a program storing completed
packets in an array can declare the following resolver.

```rust,ignore
impl Persistent<[u64; M]> for ChannelRef {
    type State = State;

    fn resolve<'a>(&self, state: &'a State) -> &'a [u64; M] {
        &state.packets[self.0 as usize]
    }
}
persistent!(pub packet, ChannelRef, M);
```

The last argument counts **words**. WGC emits a direct call to
`packet::resolve` wherever an execution needs the packet. The program
must keep each published key valid and its payload unchanged until the last
WG2 read. A key can be an index that survives vector growth. The DSL never
interprets the index. WG2 shares `&State` across workers, so the state must
implement `Sync` and resolution must be allocation-free.

For programs using persistent reads, `witness::generate()` returns
`(FrozenRecords, outputs)`. With custom inputs, bundle the state and its
records before starting WG2.

```rust,ignore
let mut state = program::State::default();
let (records, outputs) = witness::wg1(&mut state, &inputs);
let frozen = witness::FrozenRecords::new(state, records);
let prepared = writer::allocate(&frozen, threads, &writer::BalancedStaticScheduler);
let witness = writer::write(prepared);
```

Keep all records in a batch in the same key namespace.

### Separating execution from constraints

`b.left` and `b.right` declare permutation tuples. They have no execution effects.
WG2 computes each tuple from the same affine expressions as the matrices.
WG2 stores each permutation side in one flat buffer. Read one instance with
`result.permutation_instance(component, instance, side)`. The tuple widths
in `TUPLE_BITS[component][side]` are in bits. Only the end of the instance
is padded to a word boundary.

`AffineU<BITS>` and `AffineWord<C>` optionally check widths in the frontend.
`b.typed::<BITS>(x)` checks an exact conversion. `b.normalize_words(&values)`
splits each input independently into `C::WORD_BITS` chunks, low first,
zero-extending the final chunk. A program can accept `WordInputs<C>` to
support both typed words and mixed-width `AffineUN` values. Normalization
creates affine expressions during build and requires no additional witness.

### Per-component metadata

Set `Config::Metadata` to `()` when the program has no resource counts.
A program that reserves channels can track their count during build.

```rust
#[derive(Default, Metadata)]
pub struct ComponentMetadata {
    pub channels: usize,
}
```

Each component starts with fresh metadata. The program increments
`b.metadata().channels` in `new_channel`. Forwarding or using a channel
leaves that count unchanged.
WGC emits `witness::METADATA` in numeric component order. The derive supports
named integer and boolean fields. For other types, implement
`Metadata::initializer` to emit a static Rust expression.

WG1 calls `Program::init_root` with the entry's metadata. All paths of
one entry must agree on metadata and both the private and authenticated signatures.

## Advice values and component IDs

`#[advice(pure)]` and `#[advice(stateful)]` accept values and shared
references to types implementing `AdviceValue`. Return one value, a tuple
of values, a fixed array of values, or nothing. The built-in implementations
cover `bool`, `u8`, `u16`, `u32`, `u64`, `u128` and `U<N>`.

```rust
use rcs::dsl::build::{advice, Config, SpawnExt, U};

#[advice(stateful, config = C: Config)]
pub fn visit<const N: usize, T: SpawnExt<N>>(
    state: &mut T,
    #[width(C::COMPONENT_ID_BITS)] cid: U<N>,
    x: U<64>,
) {
    state.spawn(cid, &x.words());
}

#[advice(pure)]
pub fn pair<const N: usize>(x: U<N>) -> [U<N>; 2] {
    [x, !x]
}
```

The builder infers each width parameter from a `U<N>` or `&U<N>` input.
Repeated uses of `N` must agree. Other inputs and outputs can use expressions
such as `U<{N / 2}>`. The builder checks arithmetic and storage limits before
generating code. Each site gets a direct call with concrete width arguments.

Use `#[width(expression)]` to require a particular bit width at DSL build
time. In the example, `visit::apply(b, [cid, x])` infers `C` from `Builder<C>`
and checks `cid.bits() == C::COMPONENT_ID_BITS`. The dispatcher checks the numeric
dispatch ID when it becomes available.

WGC passes a one-word argument to `invoke_native` as a `u64` by value, even
when the logical width is smaller. Wider arguments use fixed-size word
arrays. The adapter decodes the declared advice type in its defining crate.
WGC chooses frame offsets, and Rust checks array lengths
and destination widths during compilation. The public `invoke` adapter still
validates slices and untyped ports supplied by hand. WG1 shares a frame borrow
across independent input projections, ending the borrow before a callback
can grow the frame table. The publication base remains valid across callbacks.

The same syntax works for program-defined traits. The name before the colon
in `config = Memory: RamConfig` is local to the generated `apply` method.

```rust
trait RamConfig {
    const ADDRESS_BITS: usize;
    const CELL_BITS: usize;
}

#[advice(pure, config = Memory: RamConfig)]
fn read_half<const A: usize, const V: usize>(
    #[width(Memory::ADDRESS_BITS)] _: U<A>,
    #[width(Memory::CELL_BITS / 2)] value: U<V>,
) -> U<V> {
    value
}
```

Each value occupies one DSL lane of `AdviceValue::BITS` bits. The builder checks widths
and ownership. It cannot distinguish different native types of equal width.
Generated code calls the codecs in the advice's defining module, so type
aliases and private helper types work. Keep codecs allocation-free and make
`encode` and `decode` inverse operations. Each lane uses a whole number of
little-endian `u64` limbs with zero padding in the high bits. Advice results
need separate constraints if the proof relies on their correctness.

## Program configuration

Each affine component takes one builder. The builder borrows the program's
configuration for the duration of the build. Use `b.config()` in the body or
in the input widths, for example `#[component(unconstr_inputs = [b.config().address_bits()])]`.
Widths are evaluated before input allocation. Use `b: &mut Builder` as shorthand
when the component needs no named configuration type.

A library can add methods to the builder with `#[builder_extension]`. The
[WG1 library](../../component-libraries/wg1/library.rs) defines a calling
convention with one 64-bit argument and one 64-bit result.

```rust
#[builder_extension]
pub trait Call: CallConvention {
    fn call(b: &mut Builder<Self>, target: AffineUN, args: [AffineUN; 1]) -> [AffineUN; 1];
}
```

The macro generates `CallExt` for every `Builder<C>` where `C: Call`. In other
modules, import `CallExt` for method syntax and `Call` for the bound. Multiple
capabilities compose with ordinary Rust bounds such as `C: Call + RamAccess`.
Put type and const parameters on individual operations. The extension trait
itself takes no generic parameters.

```rust
#[component(wtns_inputs = [64])]
fn branch<C: Call>(b: &mut Builder<C>) {
    let x = b.wtns_input(0);
    let [result] = b.call(id!(leaf), [x]);
    b.wtns_return([result]);
}
```

A program can implement `Call::call` by delegating to `b.call_sync(target, &args, [64])`.
For each component declaring `wtns_inputs`, Build materializes those arguments
and runs `CallConvention::accept` once before the component body. Its constraints
become ordinary IR. The body reads the returned expression with
`b.component_id()`. The builder uses that same expression for a loop repeat
and for the matching right tuple after the body supplies its results.
Both use `CallConvention::call_tuple`. The default order is all witness
arguments, all witness results, the target ID, then the byte `1u8`. For the example below, the encoded tuple has two 64-bit lanes,
16 target bits and 8 terminator bits. The terminator preserves the end of the tuple under zero
extension. The program must agree on the argument and result widths for
each target. Override the encoder to change both sides together.

```rust
impl Config for ProgramConfig {
    type Metadata = ();
    const WORD_BITS: usize = 64;
    const COMPONENT_ID_BITS: usize = 16;
    const FIELD_BITS: usize = 128;
}
impl CallConvention for ProgramConfig {}
```

`WORD_BITS`, `COMPONENT_ID_BITS` and `FIELD_BITS` count bits.
Registry declarations have no config parameter. Each build borrows one config
that satisfies the requirements of every component in the flattened registry. The default `()` configuration uses 64-bit IDs. The current
field backend supports only the default 128-bit field encoding.

Use `witness::target(witness::id!(wg1::leaf))` to obtain a native
`U<{witness::ID_BITS}>`. Regenerate WG1 after changing the width.

### Component registries

A library can export a bundle without choosing a configuration. The WG1
[component library](../../component-libraries/wg1/library.rs) declares

```rust
component_registry!(pub CALLS: [branch, leaf]);
```

A program combines the bundle with its own root.

Declare component libraries in the program's Cargo dependencies. Codegen
uses Cargo's dependency graph to link libraries under `component-libraries/`
into the generated crates by their Rust library names. The example directory
and the dependency alias can both differ from the library name.

```rust
component_registry!(COMPONENTS: [root, ...wg1::CALLS, arithmetic, widths]);

const FIRST_CALL: usize = rcs::literal_id!(COMPONENTS; wg1::branch);
```

Write `component`, `component as symbol`, `component = 7`, or
`component = 8..=11`. The first introduction sets the display name.
Nested bundles flatten in place. Repeating a component merges its fixed
IDs and inclusive ranges. Unpinned introductions share those assignments.
A component with no pins gets the lowest free ID in first-introduction order.
Different components cannot claim the same ID. Unassigned IDs fail dispatch.

```rust
component_registry!(OPS: [add, sub, illegal = 2..=255, illegal]);
```

This builds three bodies. The last body handles 254 opcodes. For components
declaring `wtns_inputs`, the default `CallConvention::accept` requires one ID.
For multiple IDs, implement `accept(b, ids, args)` on the configuration.
Build supplies `ids` automatically. Extract the opcode from authenticated
arguments and emit constraints proving that it belongs to the assigned set.
Return that expression for the body and receipt. The [dispatch test](../../tests/dispatch.rs)
shows a mask check for opcodes 8 through 11. The backend-owned Keccak port
requires one dispatch ID, which may follow an entire range of opcode IDs.

`ids.ranges()` exposes sorted, merged inclusive pairs. `ids.iter()` expands them
lazily. `ids.primary()` returns the smallest ID. `ids.single()` returns an
option. `ids.contains(id)` tests a Rust integer during Build. A symbolic
opcode needs circuit constraints.

Generated `target`, `wg1_at`, worker dispatch and allocation hints use dispatch IDs.
`component_index(id)` resolves an entry. `BuiltProgram::component_ids(entry)`
gives its aliases. `BuiltProgram::paths(entry)` lists the physical indices
of all its paths. Index WG2 layouts by `record.component`.

Each `#[component]` supplies a `BuildComponent<C>` implementation conditional
on its trait bounds. Rust checks those bounds when compiling the call to
`build(&config)`. The same registry can build different relations for different
configurations, with one relation per path in each build. The component list,
aliases, and pins determine the numeric IDs. Changing only the configuration
preserves them. WGC type-checks the concrete WG1 calls to check state capabilities
before publishing the generated crates.

Use `id!(callee)` for the canonical ID as a circuit value. For its numeric ID use
`literal_id!(COMPONENTS; callee)` in a constant or `literal_id!(linked callee)`
during lowering. Import aliases work because lookup uses the canonical
component identity.

## Witness values and image destinations

Executor-only inputs and advice results start as private computation handles
(`Val`). They can feed other advice or become WG1 outputs. To use one in
a constraint, affine helper or permutation tuple, call `b.to_wtns` to get
an `AffineUN`. Reusing the same value reuses its witness slot.

```rust
let value = b.unconstr_input(0);
let shift = b.unconstr_input(1);
let [result] = lshift::apply(b, [value, shift]);
let result = b.to_wtns(result);
```

This allocates only the result. The example still needs constraints to
check the shift. See [left_shift](../../examples/left_shift/program/src/lib.rs)
for the full check. For mixed advice arguments, convert an affine
expression to a `Val` with `.into()`.

WG1 records inputs and stateful results needed by a reachable writer.
WG2 reads those records and recomputes pure advice as needed
for W and its images. A private output remains available to WG1 callers.
`evaluate_outputs(w)` returns `None` for that lane because W alone cannot
recover it.

For example, this component fragment allocates three witness slots.

```rust
let x = b.to_wtns(b.unconstr_input(0));
let y = b.to_wtns(b.unconstr_input(1));
let sum = b.apply(xor, (x, y));
let z = b.and(sum, y);
b.left(&[z, sum]);
```

Here `x`, `y` and `z` each occupy a witness slot. The expression `sum` feeds
both Boolean A and the left permutation image without a witness slot of its
own. Boolean C and the first tuple element both read the same `z`. Using
`b.assert_and(sum, y, supplied)` instead writes the supplied expression to C
without allocating a product or replacing the supplied value.

- `component.witnesses()` yields each `WitnessUN` once. Use
  `component.witness.parts(w.location)` for its physical parts in W.
- `component.targets()` yields each `TargetUN` assignment. Its `expression`
  is the value to write. Use `component.image_layout(t.location.image)`
  and then `.parts(t.location)` for its physical parts in that image.

The two location types are distinct. Use the offsets for placement regardless
of the order in which the values become available.

## Field coefficients and exported matrices

Use `b.field_scale(x, coefficient)` for a build-time coefficient in LeanVM's
128-bit binary extension field. The low word holds `c0` and the high word
holds `c1`. For example, given two 128-bit inputs and `use rcs::dsl::build::primitives::*`,

```rust
let x = b.to_wtns(b.unconstr_input(0));
let y = b.to_wtns(b.unconstr_input(1));
let a = b.field_scale(x, rcs::E::new(3, 5));
let sum = b.apply(xor, (a, y));
let z = b.field_mul(sum, x);
```

The two inputs and the product occupy witness slots. Only the product adds a field constraint.
A scale remains a shared application, so `b.apply(split, (a, 64))` slices the result
after multiplication. WG1 emits native field multiplication. The sparse
reference expander derives binary rows from the images of the basis vectors.

`cargo xtask codegen` writes static matrix definitions to
`.local/<name>-matrices/src/lib.rs`. The example imports them as
`matrices::PROGRAM`. Use `witness::component_index(id)` to index `PROGRAM.components` by dispatch ID.
Each component has separate Boolean and field ABC blocks, plus both sides
of one permutation.

Each call to `b.left` or `b.right` appends one nonempty tuple to that side.
The encoding is direct concatenation in declaration order, least significant
bit first within each lane. There is no padding between lanes or tuples.
Only the end of each side of an instance rounds up to a whole word.

For example, `b.left(&[tag, value])` with widths 3 and 64 puts the tag at
bits 0–2 and the value at bits 3–66. The next tuple starts at bit 67.
To put the tag last, write `b.left(&[value, tag])`. Scopes preserve this order.
The exported `left.tuples` and `right.tuples` retain tuple boundaries and
store one `(bit_offset, expression_index)` pair per lane. Read the width from
`expressions[index].bits`. The program defines the tag and field widths.
The builder does not check the global permutation.

The [verifier statement](../../docs/protocol.txt) appends public tuples to the
same two sides. Each inner vector in `Statement.left` or `Statement.right`
starts at word zero. Pack its lanes in declaration order and zero the unused
high bits of its last word. A tuple in WG2 can start halfway through a word,
so use the exported tuple boundaries when comparing it with a public value.
Public additions are independent of WG1's choice of root and `b.unconstr_return()`.

Witness and Boolean ABC slots below 64 bits round up to the
next power of two. A 21-bit value uses 32 bits. Wider values occupy their
exact width in descending power-of-two parts, low bits first. For example,
two 96-bit values can share three words. Their low halves each occupy a
64-bit word and both high 32-bit parts share the third word. Field ABC keeps
one 128-bit slot per field element. WG2 clears subword padding and rounds
each image's final storage to whole words. Matrix expressions use logical bits.
Each formula XORs its constant with
its source ranges. An empty constant denotes zero.

### Allocation groups

Use `#[scoped]` on a helper whose allocations should stay together. The
first parameter is a mutable builder. Call the helper like a Rust function.

```rust
use rcs::dsl::build::{Builder, component, scoped};

#[scoped]
fn swap(b: &mut Builder, first: usize) {
    let x = b.to_wtns(b.unconstr_input(first));
    let y = b.to_wtns(b.unconstr_input(first + 1));
    b.left(&[y, x]);
}

#[component(unconstr_inputs = [64, 64, 64, 64])]
fn pairs(b: &mut Builder) {
    swap(b, 0);
    swap(b, 2);
}
```

Both calls place the same 128-bit swap matrix at different offsets.
Helpers can nest and can take `&mut Builder<C>` with explicit config bounds.
Ordinary helpers allocate in the enclosing scope. Reusing an existing
witness handle leaves its original placement unchanged. A scope has no
component ID or scheduler job. Only explicit permutation operations emit tuples.

Use `component.scopes()` to inspect invocation IDs, parent IDs and helper
paths in build order. Even a call that returns early without allocating has
an invocation ID. Its group contributes no physical regions.

The builder maintains five physical layouts for W, Boolean ABC, field ABC,
left and right. Each ABC family uses the same row offsets in all three lanes.
For W and ABC the allocator places larger parts first within a group,
preserving insertion order on ties. It bundles the parts into aligned
power-of-two regions called bags. Slots of 64, 16, 16 and 8 bits form bags of 64, 32 and 8
bits. The two 16-bit slots stay together when the parent places those bags.
Each bag is contiguous. Different bags of the same group may be separated
by other allocations. Grouping adds no padding. On the left and right
images, a scope simply marks the consecutive bits it appended for V-SPARK.

On a finalized component, `layout.bags()` exposes the tree in physical order.
Group zero is the component root. A group's ID links its regions across
layouts. `location.index` identifies a slot in allocation order within one
layout. Each `Part` maps `bits` consecutive bits starting at `logical` in the
value to `offset` in the physical image. Use `layout.bit_offset(location, i)`
for bit `i`. The shorthand `layout.offset(location)` locates only bit zero.
WGC resolves these offsets before emitting the writer.

### Reference evaluation

Use `PROGRAM.evaluate(id, Image::Field(0), &witness_words)` to inspect
the field A image for one packed instance. This reference evaluator
allocates temporary buffers and runs independently of WG1.

### Sparse verifier input

For an explicit naive key, lower the eight images of each component into
a sparse tensor. The source columns are bits of the same
physical witness that WG2 writes. Each Boolean row occupies one bit and
each field row uses the two limbs of one extension field element.

```rust
use rcs::dsl::build::Program;
use rcs::protocol::Profile;

let built = program::Target::build_with_kernels(affine_kernels::extract).unwrap();
let sparse = built.lower_sparse(Profile::default()).unwrap();
```

The application defines its calling convention. The default pairs the caller's
left tuple with the callee's right tuple. Two 152-bit calls occupy five consecutive words
in WG2. In the verifier each occupies three words, with zero extension
in the last word. The slot stride rounds the maximum tuple length up to a
power of two in words.

The root selects where WG1 starts. To bind any inputs or outputs publicly,
emit corresponding tuples and put their counterparts in `Statement.left`
or `Statement.right`. Calling `b.unconstr_return` alone only affects execution.
See the [mixed component proof](../../tests/sparse.rs) for an example.

### V-SPARK maps

For programs using static maps, `cargo xtask codegen` writes the V-SPARK package
under `.local/<name>-vspark/`. XMSS and EVM block use this directory for
[prepared keys](#prepared-v-spark-keys) instead. Each component has eight
maps from the same physical witness to Boolean A/B/C, field A/B/C, left and
right. Tuple boundaries stay in `matrices::PROGRAM`.

```rust
use rcs::dsl::build::Image;

let maps = vspark::PROGRAM.load();
let left = maps.evaluate(id, Image::Left, &witness_words);
assert_eq!(left, matrices::PROGRAM.evaluate(id, Image::Left, &witness_words));
```

The [lowerer](build/vspark/lower.rs) composes helpers into sparse blocks of
up to 64 rows by 64 columns. It counts reads backwards from the eight images
and releases each intermediate transform after its last use. A running XOR
can reuse the accumulator's blocks when no other expression needs them.
The [hierarchical pass](build/vspark/hierarchy.rs)
splits blocks at scope boundaries on both axes, including within a word.
It emits nested sums with offsets relative to the enclosing regions.
Equal submatrices can share definitions across invocations. Different widths
or connections to external inputs can increase the number of definitions.

[Recursive subdivision](build/vspark/subdivide.rs) also works without
`#[scoped]`. It divides the longer axis at an aligned power of two and tries
the other axis if the cut would split a child placement. A partial final
region keeps its exact dimensions. The builder interns children before their
parents, so repeated regions with the same relative placements reuse an ID
even across components. Only repetitions aligned to the chosen subdivision
are discovered. The final pass folds single-use automatic sums into their
parents while retaining scope boundaries, image roots and field multipliers.

For a 64-bit field multiplier, the recursive builder groups basis powers
into six-bit windows. Once two constants share a window at the same
position, its partial sum can be stored once. A window used only once
is inlined. The flat and scoped builders keep each multiplier as one sum.
See [src/dsl/build/vspark/subdivide.rs:7-40](https://github.com/morgana-gpt/zoltraak/blob/0f48c38da0aec69c5f3cf71ead87305557106c7c/src/dsl/build/vspark/subdivide.rs#L7-L40)
and the [program sizes](../../docs/benchmarks/recursion-components.md#static-sizes).

After affine extraction, compare three descriptions of the same physical
layout with `built.lower_vspark_flat()`, `built.lower_vspark_scoped()` and
`built.lower_vspark()`. The first places leaves directly, the second follows
explicit groups, and the third also discovers repeated regions recursively.
Code generation and verifier key construction use the recursive form.
All three builders check the final graphs against the naive sparse maps,
one image at a time. They compare the dimensions, every coefficient and
the affine constant. A mismatch stops construction.

The V-SPARK key binds the final dictionary, affine roots, constants and
tensor windows to Fiat–Shamir. The [protocol](../../docs/protocol.txt)
specifies the Keccak encoding. An explicit naive key for the same tensor
has its own ID. To compare the two, evaluate both matrices at the same
point and verify each proof with its original key.

When folding, the prover reuses intermediate matrix images and chooses
equality table widths separately for the forward and transpose products.
[src/protocol/vspark.rs:144-148](https://github.com/morgana-gpt/zoltraak/blob/9b32a142d0ec00ea21d26157a81b08032e1d65df/src/protocol/vspark.rs#L144-L148) exposes the chosen widths.
The widths depend on the requested prefixes and leave the key digest
unchanged. See [fold measurements](../../docs/benchmarks/recursion-components.md#inside-the-fold).

Verifier-only builds discard the checked sparse images as they go. With
the prover feature, the key also keeps sparse entries to reconstruct
witness images when a caller supplies only packed frames.

The overhead benchmark times reference evaluation of all eight images for
every instance in a trace. Construction and loading are outside the timer.

A full block becomes a base-field multiplier only if it agrees on every
basis vector. A binary leaf stores explicit row and column counts and one
`u16` per nonzero coefficient, encoded as `(column << 6) | row`. Entries
are strictly increasing, so a coordinate occurs at most once. Empty rows
and columns need no entries. All components share one dictionary.
The generated declarations contain dictionary indices. Calling `load()`
allocates checked handles for reference evaluation. WG1 and WG2 use their
existing compiled kernels and never load these maps.

`vspark::PROGRAM.stats().binary_bytes` counts the coordinate payload
alone. The full statistics count unique definitions, placements
inside unique sums, maximum nesting depth and static bytes before compiler
pooling. Leaves have depth zero. Total bytes
include component descriptors and packed constants. They exclude the separate
tuple metadata, generated code and evaluation scratch space.

## Writing affine helpers

Use `U<N>` for a native unsigned value of **N bits** inside a helper.
Inside a component, `b.wtns_input(i)` returns an `AffineUN` handle. The builder
infers the helper's widths from those handles.

```rust
use rcs::dsl::build::{affine, component, Builder, U};
use rcs::dsl::build::primitives::{split, join};

#[affine]
pub fn mix<const N: usize>(x: U<N>, y: U<N>, #[constant] k: usize) -> U<N> {
    x ^ (y << k)
}

#[component(unconstr_inputs = [64, 64])]
pub fn example(b: &mut Builder) {
    let x = b.to_wtns(b.unconstr_input(0));
    let y = b.to_wtns(b.unconstr_input(1));
    let v = b.apply(mix, (x, y, 8));
    let (lo, hi) = b.apply(split, (v, 17)); // 17 low bits and 47 high bits
    let swapped = b.apply(join, (hi, lo));
    b.unconstr_return([swapped]);
}
```

Use a single argument directly or pass multiple arguments in a tuple in
declaration order. Constants stay in their declared positions. Fixed Rust
integers, booleans, arrays and tuples are also supported. Their structure
is preserved when the builder replaces scalar values with handles.

A bare `U<N>` input binds `N`. Repeated occurrences must have equal widths.
Width expressions in signatures accept checked `+`, `-`, `*`, `/` and
parentheses. For example, `(U<N>, U<M>, U<{N / M}>)` accepts widths
`(64, 16, 4)`. Supply any remaining widths at the end of the arguments
in generic parameter order. For example, `b.apply(zero_ext_high, (x, 128))`
extends to 128 bits. A predicate such as `#[affine(M >= N)]` adds a
build-time precondition. The macro makes each compound width expression a separate
const parameter of the native method. This keeps checked width arithmetic
in the DSL build and nightly feature gates out of component crates.

The [standard helpers](build/primitives.rs) use the same interface.
[Native storage](../../witness-runtime/src/uint.rs) supports all integer widths
from 1 through 65,536 bits. For example, `U<8>` is one byte and `U<64>` is one word. Widths above 128 bits use fixed arrays of little-endian
`u64` limbs. For example, `U<21>` uses a `u32` and `U<129>` uses three limbs.
The final limb has zeroes above the logical width. `from_words` discards
high padding bits and arithmetic wraps at the logical width.
Shifts by at least the width return zero. Addition and
subtraction wrap. Integer operations with carries are generally nonlinear.

The runtime uses the [pinned nightly](../../rust-toolchain.toml) to compute
the scalar width and limb count at compile time. Six scalar layouts cover
`bool` and the unsigned integers from `u8` through `u128`. One generic array
layout covers wider values. WGC specializes helper and advice calls.

### Raw bytes

For whole-byte values, use little-endian slices and give the output
width in bits at each mutable buffer's argument position.

```rust
#[affine]
pub fn reverse_bytes(input: &[u8], out: &mut [u8]) {
    for (dst, src) in out.iter_mut().zip(input.iter().rev()) {
        *dst = *src;
    }
}

// In a component, request an eight-byte output.
let reversed = b.apply(reverse_bytes, (x, 64));
```

Each output starts as a zeroed, fixed-size stack array. Multiple buffers
return a tuple in declaration order. See [the example](../../component-libraries/wg1/library.rs).

### Witness generator compilation (WGC)

`cargo xtask codegen` collects distinct helper specializations by function,
widths and scalar constants. It emits one fixed-size Rust function per
specialization in `.local/<name>-affine-kernels/kernel_<helper>/src/lib.rs`.
Helpers must be public and accessible from the generated child crate. WG1
and WG2 call these functions directly. The parent contains extraction probes
in the order expected by the program.
Repeated applications to identical handles share their result.

WGC probes the compiled functions on zero and each one-hot input, then
checks the compressed terms on all ones and 32 random inputs. A mismatch
reports a counterexample and stops generation. These checks can catch
mistakes but cannot prove affinity. Helpers must be deterministic and
defined on every input.

The DSL build alone records signatures and applications. Run WGC before
reading matrices or evaluating component expressions. The generated
`affine-kernels` crate enables its `extract` feature for WGC, reference
tests and the WG1 build script. The script compares the current affine
terms with the `terms.json` used to generate the matrices. If a helper's
behavior changes, Cargo reports the command to regenerate that program.
Witness execution uses only the native functions.

The check covers the specializations already generated. Run
`cargo xtask codegen` after changing the component graph, width arguments,
constants or layouts, even if the existing helpers still compute the same maps.

## Initial WG1 allocation hints

A program may implement `Program::allocation_hints()` to return
`&'static [(usize, usize)]`. Each pair is a registry-resolved component ID
and an estimated instance count per root execution. The default is empty.
Use `literal_id!(COMPONENTS; component)` to resolve a component.

Before collecting a group of roots, the application can reserve record storage.
The generated WG2 crate supplies record strides, so callers specify counts only.

```rust
let mut records = writer::Records::default();
writer::reserve_records(&mut records, Target::allocation_hints(), root_count);
// Run WG1 roots into records, then pass records to WG2.
```

Each run starts with its supplied hints. They need no measurements from earlier
executions. Missing and underestimated hints allow normal vector growth.
Overestimates leave spare capacity and do not create component instances.
The XMSS application reserves storage for each group before executing its roots.
