# Writing programs in the typed DSL

## Standalone witness generation in `dsl::build`

Widths are bit counts. Native `U<N>` values, inputs, advice and witness slots
support every width from 1 to 65,536 bits. For example,
`#[component(inputs = [64, 16, 1])]` declares a word, a 16-bit value and a bit.
`b.apply(split, (x, k))` returns the low `k` bits and the remaining high
bits, in that order. The builder checks `0 < k < x.bits()`. To halve an
even-width value, pass `x.bits() / 2`. Shift amounts count bits.
`b.apply(join, (lo, hi))` places `lo` in the least significant bits and
`hi` above it. The result width is the sum of the two logical widths.

From the repository root, generate WG1 and WG2 for all examples and run one.

```sh
cargo xtask codegen
cargo run --locked --manifest-path examples/wg1/Cargo.toml
```

To regenerate one program, pass its name to codegen. Each program has its
own generated crates under `.local/`. All examples use the same harness.

```sh
cargo xtask codegen ping_pong
cargo run --release --locked --manifest-path examples/ping_pong/Cargo.toml --features no-alloc -- 4
cargo xtask codegen ram
cargo run --release --locked --manifest-path examples/ram/Cargo.toml --features no-alloc -- 4
cargo xtask codegen left_shift
cargo run --release --locked --manifest-path examples/left_shift/Cargo.toml -- 1 --bench
cargo xtask codegen arithmetic
cargo test --locked --manifest-path examples/arithmetic/Cargo.toml
```

The first argument sets the thread count. Add `--bench` to measure the
whole trace, including WG1, allocation, WG2 and cleanup. The harness warms
up once and reports the mean and sample standard deviation of ten batches.
These small fixtures include worker startup costs and generate no proof.

### Measuring witness generation overhead

After codegen, run the single-threaded comparison against handwritten Rust.

```sh
for example in left_shift ram wg1 ping_pong arithmetic; do
    cargo bench --locked --manifest-path "examples/$example/Cargo.toml" --bench overhead
done
```

Each example's `baseline.rs` implements the native calculation, direct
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
  In ping-pong the two XORs cancel, so optimized native outputs are constants.
- Allocation includes planning and buffer preparation. Both writers use
  batches of 64 prepared destinations. The handwritten writer overwrites
  initialized slices. WG2 consumes its plan, dispatches batches and returns
  owned images. The difference includes that bookkeeping. Image cleanup
  occurs outside both writer timers.
- End-to-end runs the generated phases together, including cleanup. Treat
  the isolated phases as separate experiments. They have different memory
  lifetimes and their times need not sum to the end-to-end time.

### Example programs

- [Ping-pong](../../examples/ping_pong/program/src/lib.rs) shows how B can
  delegate a reply to C while A waits on the original channel.
- [RAM](../../examples/ram/program/src/lib.rs) updates address 1 from 20 to
  30 to 40. The entry component fixes both memory boundaries. Stateful
  advice records the previous timestamp and gap for each access. The
  [trace test](../../examples/ram/tests/trace.rs) compares the logical
  call and memory tuples in one permutation after decoding the packed lanes.
- [Left shift](../../examples/left_shift/program/src/lib.rs) shifts
  `0x0123456789abcdef` by 13. WG1 computes the result with a native shift
  in pure advice. WG2 also computes the mask. The component constrains the
  mask bits and checks that the cleared input times the shift factor equals
  the zero-extended result.
- [Arithmetic](../../examples/arithmetic/program/src/lib.rs) adds two 64-bit
  words and a carry bit. Its other components exercise small and multiword
  operands, including a 129-bit value with a partial final limb.

The [runner](../../examples/wg1/main.rs) passes `witness::generate` to the
[harness](../../examples/common/harness.rs). The harness runs discovery, allocates the final buffers and calls the
generated WG2 writer. It prints the witness length, discovery records and
outputs. It has no dependency on the concrete program state.

The [program crate](../../examples/wg1/program/src/lib.rs) is shared by
`xtask` and WG1. It builds independently of generated code. Both use one
entrypoint, `program::Target`. Export a type implementing the
[`Program` trait](build/program.rs) from `lib.rs`.

```rust
pub use program::MyProgram as Target;
```

The example implements the trait in `program.rs`.

```rust
pub struct MyProgram;

impl Program for MyProgram {
    type Config = ProgramConfig;
    type State = ProgramState;
    type Inputs = [u64; 2];

    fn build() -> BuiltProgram {
        COMPONENTS.target(root::ID)
            .build(&ProgramConfig { call_perm_id: 42 })
            .unwrap()
    }

    fn inputs() -> Self::Inputs {
        [literal_id!(COMPONENTS; branch) as u64, 5]
    }
}
```

`xtask` calls `Target::build()` to get the linked relations and layouts.
WG1 initializes `State` with `Default` and reads the root inputs through
`AsRef<[u64]>`, so an array or a vector works. Advice and affine helpers
called across crate boundaries must remain accessible at their definition
paths. The example keeps `call` and `components` public for their advice functions.

- [program.rs](../../examples/wg1/program/src/program.rs) selects the registry,
  entrypoint, and example inputs.
- [components.rs](../../examples/wg1/program/src/components.rs) defines the
  local root alongside components imported from the
  [reusable library](../../component-libraries/wg1/library.rs).
- [config.rs](../../examples/wg1/program/src/config.rs) and
  [state.rs](../../examples/wg1/program/src/state.rs) supply the concrete
  build configuration and mutable application state.
- [call.rs](../../examples/wg1/program/src/call.rs) implements the library's
  calling convention and defines the stateful advice that executes a child.

Code generation writes the resolved `COMPONENT_IDS` table and visit functions
to `.local/wg1-witness`. Each `generate()` starts fresh. To reuse application
data across runs, pass your own program state.

```rust,ignore
let (records, outputs) = witness::wg1(&mut state, inputs);
```

The root takes inputs as `&[u64; N]` and returns `(Vec<Instance>, [u64; M])`.
Outputs are zeroed local arrays returned by value, with no output heap allocation.
Tasklet intermediates are local variables and arrays, with no shared scratch storage. Each run gets
fresh discovery records. For a single component test, `witness::wg1_at::<M>(&mut state, index,
inputs)` takes an input slice and checks input and output lengths at the selected registry index. Both entry
points use the program's spawning policy for nested calls.

## Unsigned arithmetic

Import [the helpers](build/helpers/mod.rs) as ordinary Rust functions.

```rust,ignore
use rcs::dsl::build::{helpers::*, *};

#[component(inputs = [64, 64, 1])]
pub fn add_word(b: &mut Builder) {
    let [x, y, cin] = [0, 1, 2].map(|i| b.witness_input(i));
    let (sum, cout) = carrying_add(b, x, y, cin);
    b.outputs(&[sum, cout]);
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
#[component(inputs = [21, 21])]
fn multiply(b: &mut Builder) {
    let [x, y] = [0, 1].map(|i| b.witness_input(i));
    let product = mul(b, x, y);
    b.outputs(&[product]);
}

#[component(inputs = [21, 21, 42])]
fn check_product(b: &mut Builder) {
    let [x, y, claimed] = [0, 1, 2].map(|i| b.witness_input(i));
    assert_mul(b, x, y, claimed);
}
```

WG1 computes the requested product directly. WG2 also generates the partial
products and intermediate accumulators. Row i selects x when bit i of y is
set. Adding this row to the previous accumulator gives the next product
bit and twice the next accumulator. The final accumulator must equal the
high half of the product.

For widths 3 through 64 the helper packs the partial products and addition
checks into two N²-bit Boolean rows. At 21 bits, these are two 441-bit rows,
each padded to 512 bits. The example uses 18 witness words including inputs,
and 16 words per Boolean image. Other widths use separate rows. The full
product must fit in `U<65536>`. Constraint count grows quadratically, and
separate rows can incur substantial padding just above a power of two.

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
[execution plan](build/execution.rs) per component. It maps each value to
its producer and dependencies and assigns word offsets to inputs, stateful
advice results and outputs. Either generator can run first.

WG1 records every input and stateful result, including private values that
never become witness. Its tasklets compute the prerequisites of effects and
requested outputs. WG2 starts from the witness and image destinations and
loads only the records those writes need. If both phases need a pure result,
each computes it locally. Calling `b.to_wtns` on that result adds it to the
witness without adding it to the discovery record.

## WG2 and static scheduling

`cargo xtask codegen` builds `.local/wg2-witness` independently of WG1.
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
counts, bases and strides. The [writer tests](../../examples/wg1/tests/writer.rs)
show how to compare each image to the exported matrices.

To check for allocations in the full write call, including pure advice and
buffer finalization, run the example in isolation.

```sh
cargo run --locked --manifest-path examples/wg1/Cargo.toml --features no-alloc -- 4
```

The optional final argument is the thread count and defaults to one. The
harness reports discovery, preparation and writing times separately.
The [guard](../../examples/common/no_alloc.rs) counts Rust global allocator calls
across the process and checks the count after writing. Direct foreign
allocator calls are outside its coverage. The [isolated test](../../examples/wg1/tests/no_alloc.rs)
runs deliberately allocating pure advice on a background worker as a negative control.

### Physical layout

`writer::LAYOUTS` gives the strides in words for each registry index.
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

## State and spawning

Mark a library capability with `#[state_extension]` to forward shared and
mutable methods to the program state during discovery.

```rust
#[state_extension]
pub trait Log {
    fn append(&mut self, value: u64) -> u64;
}
```

Implement `Log` directly on `ProgramState`. Advice can then use a bound such
as `T: Log`. The state type needs no dispatcher parameter.

The [example state](../../examples/wg1/program/src/state.rs) also implements
`Spawn<ID_BITS>`. Only its `spawn` method is generic over the dispatcher.

```rust
const ID_BITS: usize = ProgramConfig::COMPONENT_ID_BITS;

impl Spawn<ID_BITS> for ProgramState {
    fn spawn<D: Dispatch>(
        &mut self,
        target: U<ID_BITS>,
        inputs: &[u64],
        outputs: &[Port],
        dispatcher: &mut D,
    ) {
        let [id] = target.words();
        let component = usize::try_from(id).expect("component ID overflow");
        dispatcher.dispatch(component, inputs, outputs);
    }
}
```

The example interprets a single limb as a registry index. A program can
supply its own mapping. Dispatch queues the child and returns immediately.
All call inputs are concrete words at dispatch. Each lane uses one or more
little-endian limbs. The runtime checks the full word count and output port widths before
queuing the child. Generated code clears unused high bits of each narrow
input before recording or using it. WG2 also masks narrow lanes when loading
records, which callers can construct independently. A program can also supply
an answer directly without creating a child record. Any policy must still
satisfy the circuit's permutation constraints, including tuple multiplicities.

Use `rcs::id!(branch)` in the DSL for an affine expression and
`witness::id!(branch)` during execution for a compile-time `usize`.
Both resolve the imported component's canonical identity, including when
the import is renamed.
Regenerate after changing the component declarations, advice signatures,
selected registry, or configuration values. Generated files stay untracked.

### Calls and deferred messages in WG1

The [ping-pong components](../../examples/ping_pong/program/src/lib.rs) use
a [program-defined communication library](../../examples/ping_pong/program/src/communication.rs).
A allocates three channels for each instance of B and passes their IDs as
ordinary arguments.

```rust
let [cx, cy, reply] = std::array::from_fn(|_| b.new_channel());
b.call([id!(component_b), input, cx.id(), cy.id(), reply.id()]);
```

`Channel` wraps a 64-bit `AffineUN`. Use `channel.id()` to forward an ID
and `Channel::from_id(wire)` to use a received ID. B passes the reply ID on
to C, which sends its result directly to A.

```rust
let [input, cx, cy, reply] = std::array::from_fn(|i| b.witness_input(i));
b.accept([id!(component_b), input, cx, cy, reply]);
let x = b.apply(shift_up, (input, 1));
b.send(Slot::Remote(component_a::ID, "x"), Channel::from_id(cx), x);
let y = b.receive(Slot::Remote(component_a::ID, "y"), Channel::from_id(cy));
b.call([id!(component_c), x, y, reply]);
```

The first element of each `call` or `accept` array is an affine logical
address. Any number of 64-bit arguments may follow, including zero.
The call uses a const-generic static advice adapter. Acceptance only emits the right tuple.
The program's `Spawn` implementation maps addresses to registry indices.
Each call has one left tuple and each acceptance has one right tuple.
Reading component inputs and declaring communication slots add no tuples.

A names its endpoints locally. B and C refer to A's names even when
another component forwards the channel ID.

```rust
let x = b.receive(Slot::Local("x"), cx);
b.send(Slot::Local("y"), cy, y);
let z = b.receive(Slot::Local("reply"), reply);
```

Inside the communication implementation, `b.slot(slot, Direction::Send, &[64])`
describes a send with one 64-bit payload. It returns the owning component's
registry index and its local slot ID. A remote reference must match a local
declaration with the opposite direction and identical payload widths.
Names in a component get dense IDs in first-declaration order. Reusing
a name in a loop reuses its ID. The runtime channel distinguishes exchanges.

The registry first runs the builders with placeholder IDs and widths of
zero, then rebuilds programs that use named slots with resolved values.
Keep slot declarations independent of these placeholders. A changed
declaration sequence fails the build. `b.slot_bits()` is the minimum
number of bits needed for the largest local ID across the program.
For A's three names it is two.

The program chooses the tuple encoding. Here the high bit of a header
marks messages, followed in the low bits by the owning component index
shifted left by `b.slot_bits()` and the slot ID. Calls use the word count
including the address as their header. The length distinguishes calls
that differ only by trailing zero arguments. WG2 writes these tuples
without transcript challenges.

WGC treats all inputs as available at entry. Calls wait for the target
and all arguments to resolve. A receive yields an `AffineUN` at build
time. During WG1 its advice receives a `Destination<u64>` that identifies
the result lane in the receiving instance. The program holds an early value
or a waiting destination in its channel table. When both are available,
`state.deliver(dst, value)` writes the lane and enables its dependents.

### Per-component metadata

Set `Config::Metadata` to `()` when the program has no resource counts.
Ping-pong defines its own type in [program/src/lib.rs](../../examples/ping_pong/program/src/lib.rs).

```rust
#[derive(Default, Metadata)]
pub struct ComponentMetadata {
    pub channels: usize,
}
```

Each component build starts with fresh metadata, including the second pass
that links named slots. The program increments `b.metadata().channels` in
`new_channel`. Forwarding or using a channel leaves that count unchanged.
WGC emits `witness::METADATA` in numeric component order. The derive supports
named integer and boolean fields. For other types, implement
`Metadata::initializer` to emit a static Rust expression.

WG1 calls `Program::init_root` with the entry's metadata. For children,
`impl Spawn<64, ComponentMetadata> for State` uses
`D: Dispatch<Metadata = ComponentMetadata>` to read
`dispatcher.metadata(component)` after routing the address. Both paths
reserve space in the same program-owned vector. Channel IDs follow the
order in which allocation advice runs, even when tasklets from different instances interleave.

Both B instances start before A sends either second message. With fresh
program state, the example produces the following trace values.

| Input | Channels (x, y, reply) | B sends x | A sends y | C replies z | A returns |
| --- | --- | --- | --- | --- | --- |
| 5 | 1, 2, 3 | 10 | 9 | 3 | 6 |
| 7 | 4, 5, 6 | 14 | 11 | 5 | 10 |

**Constraint limitation.** WG1 assigns sequential IDs from program state.
The permutation tuples bind the IDs to the calls and messages, but the
circuit does not prove that separately allocated IDs are distinct.
A malicious witness could alias channels. This example demonstrates
runtime routing and does not establish isolation against such a witness.

### Tasklets and frame lifetime

WGC groups work by the inputs and effects required to run it. Each tasklet
runs to completion. It reads inputs and recorded advice, computes its pure
prerequisites in stack locals and writes its results. Two tasklets using
the same pure prerequisite each compute it once. Stateful sites run once
per instance in declaration order. A later site can start before an earlier
reply arrives if it does not read that reply.

The [WG1 driver](../../witness-runtime/src/discovery.rs) uses one job stack.
It reverses newly queued jobs after each tasklet so they run first in
publication order. A ready successor runs directly when no earlier spawn
or publication has priority. Pure entry points bypass scheduling.

Each instance owns one contiguous block of input and advice words. WG2 reads
`record.inputs()` and `record.advice()` directly in spawn order through
the allocation plan's index lists. Join counters, destination routing and
single-assignment flags live only in WG1. Small tables are inline and grow
on the heap when necessary. Root outputs use a local array that is returned by value.

WG1 copies inputs directly into the frame. WGC resolves word offsets,
widths, join indices and publication dependencies. Generated tasklets load
advice only after publication or a preceding synchronous effect. They write
to fixed destinations and check for duplicate publication. Program callbacks
get a dispatcher that can deliver values and spawn children but cannot
schedule tasklets. A custom `Dispatch::write` callback receives an initialized
`&mut [u64]`, so WG1 clears that lane before calling it.

When the queue drains, WG1 checks that no tasklets or publications remain.
Generated release builds then return the existing frame vector directly.
Debug builds and handwritten `Scheduler::run` kernels also verify every
frame's layout and publication bitmap. Handwritten kernels use
`scheduler.advice(id, lane)`, which returns `None` until publication.

## Advice values and component IDs

`#[advice(pure)]` and `#[advice(stateful)]` accept values and shared
references to types implementing `AdviceValue`. Return one value, a tuple
of values, a fixed array of values, or nothing. The built-in implementations
cover `bool`, `u8`, `u16`, `u32`, `u64`, `u128` and `U<N>`.

```rust
use rcs::dsl::build::{advice, Config, Destination, SpawnExt, U};

#[advice(stateful, config = C: Config)]
pub fn visit<const N: usize, T: SpawnExt<N>>(
    state: &mut T,
    #[width(C::COMPONENT_ID_BITS)] cid: U<N>,
    x: U<64>,
    out: Destination<U<64>>,
) {
    state.spawn(cid, &x.words(), &[out.into()]);
}

#[advice(pure)]
pub fn pair<const N: usize>(x: U<N>) -> [U<N>; 2] {
    [x, !x]
}
```

For deferred stateful advice, declare each output as a `Destination<T>`
argument and omit the return type. The macro treats these arguments as
output wires in declaration order. The DSL call still supplies only the input
wires. Pass the destination to a child as above, or add a `Deliver` bound to
the advice state and deliver directly. One publication can feed multiple
tasklets. For multiple distinct result cells, deliver to each destination.
The runtime checks the run identity, width, padding and single assignment.
An incomplete run fails with a deadlock diagnostic.

The builder infers each width parameter from a `U<N>` or `&U<N>` input.
Repeated uses of `N` must agree. Other inputs and outputs can use expressions
such as `U<{N / 2}>`. The builder checks arithmetic and storage limits before
generating code. Each site gets a direct call with concrete width arguments.

Use `#[width(expression)]` to require a particular bit width at DSL build
time. In the example, `visit::apply(b, [cid, x])` infers `C` from `Builder<C>`
and checks `cid.bits() == C::COMPONENT_ID_BITS`. The dispatcher checks the numeric
registry index when the ID becomes available. The generated `invoke` takes
only the resolved widths and the execution state as generic arguments.

The same syntax works for program-defined traits. The name before the colon
in `config = Memory: RamConfig` is local to the generated `apply` method.

```rust
trait RamConfig {
    const ADDRESS_BITS: usize;
    const WORD_BITS: usize;
}

#[advice(pure, config = Memory: RamConfig)]
fn read_half<const A: usize, const V: usize>(
    #[width(Memory::ADDRESS_BITS)] _: U<A>,
    #[width(Memory::WORD_BITS / 2)] value: U<V>,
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
in the input widths, for example `#[component(inputs = [b.config().address_bits()])]`.
Widths are evaluated before input allocation. Use `b: &mut Builder` as shorthand
when the component needs no named configuration type.

A library can add methods to the builder with `#[builder_extension]`. The
[WG1 library](../../component-libraries/wg1/library.rs) defines a calling
convention with one 64-bit argument and one 64-bit result.

```rust
#[builder_extension]
pub trait Call: Config + Sized {
    fn call(b: &mut Builder<Self>, target: AffineUN, args: [AffineUN; 1]) -> [AffineUN; 1];
    fn receive(b: &mut Builder<Self>, id: AffineUN, args: [AffineUN; 1], results: [AffineUN; 1]);
}
```

The macro generates `CallExt` for every `Builder<C>` where `C: Call`. In other
modules, import `CallExt` for method syntax and `Call` for the bound. Multiple
capabilities compose with ordinary Rust bounds such as `C: Call + RamAccess`.
Put type and const parameters on individual operations. The extension trait
itself takes no generic parameters.

```rust
#[component(inputs = [64])]
fn branch<C: Call>(b: &mut Builder<C>) {
    let x = b.witness_input(0);
    let [result] = b.call(id!(leaf), [x]);
    b.receive(id!(branch), [x], [result]);
}
```

The [program](../../examples/wg1/program/src/call.rs) implements `Call` for
`ProgramConfig`. During the build, `b.call(target, [x])` forwards directly to
`C::call(b, target, [x])`. Mutable advice state stays in WG1.

The program implements `call` by applying its stateful `visit` advice and
emitting the left tuple `[target, argument, result]`. The callee's `receive`
emits the matching right tuple and declares its result. The root has no incoming call.

```rust
impl Config for ProgramConfig {
    type Metadata = ();
    const COMPONENT_ID_BITS: usize = 16;
    const FIELD_BITS: usize = 128;
}
```

`COMPONENT_ID_BITS` and `FIELD_BITS` both count bits.
Registry declarations have no config parameter. Each build borrows one config
that satisfies the requirements of every component in the flattened registry. The default `()` configuration uses 64-bit IDs. The current
field backend supports only the default 128-bit field encoding.

The program calls `visit::apply(b, [target, x])` inside `Call::call`.
The ID is an `AffineUN` during build. For the configuration above, WG1 emits
`visit::invoke::<16, _>` and the advice receives a `U<16>`. A computed ID of
the same width works too. `SpawnExt<N>` lets advice call `state.spawn` without handling the dispatcher.

In host code, `witness::target(witness::id!(wg1::leaf))` converts the numeric
index to `U<{witness::ID_BITS}>`. Regenerate WG1 after changing the width.
Scheduler records store numeric indices and packed limbs.

## Witness values and image destinations

Component inputs and advice results start as private computation handles
(`Val`). They can feed other advice or become WG1 outputs. To use one in
a constraint, affine helper or permutation tuple, call `b.to_wtns` to get
an `AffineUN`. Reusing the same value reuses its witness slot.

```rust
let value = b.input(0);
let shift = b.input(1);
let [result] = lshift::apply(b, [value, shift]);
let result = b.to_wtns(result);
```

This allocates only the result. The example still needs constraints to
check the shift. See [left_shift](../../examples/left_shift/program/src/lib.rs)
for the full check. Use `b.witness_input(i)` as shorthand for
`b.to_wtns(b.input(i))`. For mixed advice arguments, convert an affine
expression to a `Val` with `.into()`.

WG1 records every input and stateful result independently of witness
allocation. WG2 reads those records and recomputes pure advice as needed
for W and its images. A private output remains available to WG1 callers.
`evaluate_outputs(w)` returns `None` for that lane because W alone cannot
recover it.

For example, this component fragment allocates three witness slots.

```rust
let x = b.witness_input(0);
let y = b.witness_input(1);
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
  `component.witness.offset(w.location)` for its bit offset in W.
- `component.targets()` yields each `TargetUN` assignment. Its `expression`
  is the value to write. Use `component.image_layout(t.location.image)`
  and then `.offset(t.location)` for its bit offset in that image.

The two location types are distinct. Use the offsets for placement regardless
of the order in which the values become available.

## Field coefficients and exported matrices

Use `b.field_scale(x, coefficient)` for a build-time coefficient in LeanVM's
128-bit binary extension field. The low word holds `c0` and the high word
holds `c1`. For example, given two 128-bit inputs and `use rcs::dsl::build::primitives::*`,

```rust
let x = b.witness_input(0);
let y = b.witness_input(1);
let a = b.field_scale(x, rcs::E::new(3, 5));
let sum = b.apply(xor, (a, y));
let z = b.field_mul(sum, x);
```

The two inputs and the product occupy witness slots. Only the product adds a field constraint.
A scale remains a shared application, so `b.apply(split, (a, 64))` slices the result
after multiplication. WG1 emits native field multiplication. The sparse
reference expander derives binary rows from the images of the basis vectors.

`cargo xtask codegen` writes static matrix definitions to
`.local/wg1-witness/src/matrices.rs`. The example imports them as
`witness::matrices::PROGRAM`. Component IDs index `PROGRAM.components`.
Each component has separate Boolean and field ABC blocks, plus both sides
of one permutation. Each call to `b.left` or `b.right` adds one nonempty tuple.
Tuples may differ in length and lane widths. The exported `left.tuples` and
`right.tuples` store each lane’s bit offset and expression index in logical
order. Read its width from `expressions[index].bits`. Boolean rows count bits and field rows count elements.
Offsets in witness and permutation layouts count bits. Each witness, Boolean
ABC and permutation value occupies a contiguous slot rounded up to the next
power of two. A 21-bit value uses 32 bits, so two fit in a word. A 129-bit
value uses four words. WG2 zeroes the unused high bits and any whole padding
words. Matrix expressions read only logical bits. Field ABC keeps one
128-bit slot per field element. Each image ends on a word boundary.
Each formula XORs its constant with
its source ranges. An empty constant denotes zero.

### Allocation groups

Use `#[scoped]` on a helper whose allocations should stay together. The
first parameter is a mutable builder. Call the helper like a Rust function.

```rust
use rcs::dsl::build::{Builder, component, scoped};

#[scoped]
fn swap(b: &mut Builder, first: usize) {
    let x = b.witness_input(first);
    let y = b.witness_input(first + 1);
    b.left(&[y, x]);
}

#[component(inputs = [64, 64, 64, 64])]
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
Within a group the allocator places larger slots first, preserving insertion
order on ties. It bundles the slots into aligned power-of-two regions called
bags. For example, slots of 64, 16, 16 and 8 bits form bags of 64, 32 and 8
bits. The two 16-bit slots stay together when the parent places those bags.
Each bag is contiguous. Different bags of the same group may be separated
by other allocations. Grouping adds no padding.

On a finalized component, `layout.bags()` exposes the tree in physical order.
Group zero is the component root. A group's ID links its regions across
layouts. `location.index` identifies a slot in allocation order within one
layout. Use `layout.offset(location)` for the final bit position. WGC resolves
these offsets before emitting the writer.

### Reference evaluation

Use `PROGRAM.evaluate(id, Image::Field(0), &witness_words)` to inspect
the field A image for one packed instance. This reference evaluator
allocates temporary buffers and runs independently of WG1.

### V-SPARK maps

After affine extraction, `cargo xtask codegen` also writes `src/vspark.rs`
beside `src/matrices.rs` in each generated WG1 crate. Each component has eight
maps from the same physical witness to Boolean A/B/C, field A/B/C, left and
right. Tuple boundaries stay in `witness::matrices::PROGRAM`.

```rust
use rcs::dsl::build::Image;

let maps = witness::vspark::PROGRAM.load();
let left = maps.evaluate(id, Image::Left, &witness_words);
assert_eq!(left, witness::matrices::PROGRAM.evaluate(id, Image::Left, &witness_words));
```

The [lowerer](build/vspark/lower.rs) composes helpers into sparse blocks of
up to 64 rows by 64 columns. The [hierarchical pass](build/vspark/hierarchy.rs)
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

After affine extraction, compare three descriptions of the same physical
layout with `built.lower_vspark_flat()`, `built.lower_vspark_scoped()` and
`built.lower_vspark()`. The first places leaves directly, the second follows
explicit groups, and the third also discovers repeated regions recursively.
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

`witness::vspark::PROGRAM.stats().binary_bytes` counts the coordinate payload
alone. The full statistics count unique definitions, placements
inside unique sums, maximum nesting depth and static bytes before compiler
pooling. Leaves have depth zero. Total bytes
include component descriptors and packed constants. They exclude the separate
tuple metadata, generated code and evaluation scratch space.

## Writing affine helpers

Use `U<N>` for a native unsigned value of **N bits** inside a helper.
Inside a component, `b.witness_input(i)` returns an `AffineUN` handle. The builder
infers the helper's widths from those handles.

```rust
use rcs::dsl::build::{affine, component, Builder, U};
use rcs::dsl::build::primitives::{split, join};

#[affine]
pub fn mix<const N: usize>(x: U<N>, y: U<N>, #[constant] k: usize) -> U<N> {
    x ^ (y << k)
}

#[component(inputs = [64, 64])]
pub fn example(b: &mut Builder) {
    let x = b.witness_input(0);
    let y = b.witness_input(1);
    let v = b.apply(mix, (x, y, 8));
    let (lo, hi) = b.apply(split, (v, 17)); // 17 low bits and 47 high bits
    let swapped = b.apply(join, (hi, lo));
    b.outputs(&[swapped]);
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
specialization in `.local/affine-kernels/src/lib.rs`. Helpers must be public
and accessible from this generated crate. WG1 calls these functions directly.
Repeated applications to identical handles share their result.

WGC probes the compiled functions on zero and each one-hot input, then
checks the compressed terms on all ones and 32 random inputs. A mismatch
reports a counterexample and stops generation. These checks can catch
mistakes but cannot prove affinity. Helpers must be deterministic and
defined on every input.

The DSL build alone records signatures and applications. Run WGC before
reading matrices or evaluating component expressions. The generated
`affine-kernels` crate enables its `extract` feature for WGC and reference
tests. WG1 only needs the native functions.

## Existing `dsl::typed` interface

The DSL builds a component’s proof relation, its left and right permutation
tuples, and the witness computation that fills its committed frame. The
bundled backend uses 64-bit words, little-endian bit indices, and two words
per extension-field element.

Put reusable components and bundles under [`src/programs`](../programs).
An executable selects its registry and entrypoint and binds the compiled
witness kernels. The XMSS example keeps those choices in
[`program.rs`](../../examples/xmss/program.rs), with fixtures and timings in
[`harness.rs`](../../examples/xmss/harness.rs) and the wiring in
[`main.rs`](../../examples/xmss/main.rs).

## Build and execute a component

This example defines a component that extracts the low bit of a word and an
entrypoint that calls it. Save it as `examples/low_bit.rs` and run
`cargo run --example low_bit` from the repository root.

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

For production examples see [the XMSS call helpers](../programs/xmss_dsl/circuit.rs)
and [the recursive partition](../programs/aggregate/partition.rs).

## Bundle and link components

Keep ordinary Rust helpers unannotated. Several registered functions can
call the same helper while retaining their own identities. The compiler
uses the generated `Component` implementation as its typed build contract.

A native component can declare `#[component(inputs = N)]` on a constructor
that returns a `NativeDefinition`. The declared input width must match the
native argument projection. See the
[Keccak-f registration](../programs/xmss_dsl/circuit.rs).

A library can export a bundle without choosing a configuration. The WG1
[component library](../../component-libraries/wg1/library.rs) declares

```rust
component_registry!(pub CALLS: [branch, leaf]);
```

The [program](../../examples/wg1/program/src/program.rs) combines the
bundle with its own root and selects the registry directly.

```rust
component_registry!(COMPONENTS: [root, ...wg1::CALLS, arithmetic, widths]);

const FIRST_CALL: usize = rcs::literal_id!(COMPONENTS; wg1::branch);
```

Write `component`, `component as symbol`, `component = 7`, or
`component as symbol = 7`. The alias controls the display name. The number
pins the ID in the dense table. Nested bundles flatten in place. Pin
conflicts and duplicate components are checked across the whole registry.

Each `#[component]` supplies a `BuildComponent<C>` implementation conditional
on its trait bounds. Rust checks those bounds when compiling the call to
`build(&config)`. The same registry can build different relations for different
configurations, with one relation per ID in each build. The component list,
aliases, and pins determine the numeric IDs. Changing only the configuration
preserves them. WGC compiles the concrete WG1 calls to check state capabilities
before publishing the generated crates.

Use `id!(callee)` for a circuit value. For a numeric index use
`literal_id!(COMPONENTS; callee)` in a constant or `literal_id!(linked callee)`
during lowering. Import aliases work because lookup uses the canonical
component identity.

## Supply witness code

Choose the witness interface based on where the value comes from.

| Interface | Use it for |
| --- | --- |
| `witness_advice!` and `static_advice` | A fixed-arity Rust computation on wire values. The function body is emitted into the witness module and called directly by compiled kernels. Paths in its body must resolve from that module. |
| `advice_words::<N>("site", &args)` | Values from the application, such as a signature’s private data. The generated kernel asks the host’s `NativeHost::advice` for exactly `N` words. See the [XMSS host](../programs/xmss_dsl/witness.rs). |
| `NativeDefinition::from_relation` and `native_witness!` | A component with a prebuilt relation, an input and output projection, and a Rust function that returns its frame. See [Keccak-f](../programs/xmss_dsl/circuit.rs). |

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

Generated runners use [`NativeHost`](../../witness-runtime/src/lib.rs) for
named advice, calls outside the emitted group, and frame collection. A
frame contains committed words in the layout selected by the relation and
ports. Intermediate witness registers stay internal to the computation.
You can inspect dependencies with `program.witness_graph(id)`. The interpreter
can run components with named host advice. Components that use `static_advice`
require the compiled witness code.

## Generate and run

For the shipped programs, regenerate `.local/witness/` with the
[codegen command in the root README](../../README.md#regenerate-the-witness-generators).
For a new program, add its registry and target to the codegen driver
[`examples/program_domain.rs`](../../examples/program_domain.rs), or emit a
contiguous kernel group with `rust_witness` as in the first example. Generated
functions carry comments pointing to the source that lowered the component.

The XMSS executable attaches both compiled entrypoints to the definition from
the registry example above.

```rust
pub fn program() -> rcs::Result<XmssProgram> {
    Ok(definition()?.with_witness(
        |host, args| zoltraak_witness::xmss_1_layer::witness_verify_signature(host, args),
        |id, host, args| zoltraak_witness::xmss_batch::run(id, host, args),
    ))
}
```

The harness calls `solve` to produce the statement, commitment header, and
packed witness words. It passes those to the verifier key's `prove_owned`
method and checks the resulting proof with `verify`.

Run the shipped single-layer XMSS harness from the repository root.

```sh
cargo run --locked --release --example xmss -- --known-answers --repeats 1
```

Add `--solve-only` to execute the witness generator and pack its frames.
The regular run also proves and verifies the result.
