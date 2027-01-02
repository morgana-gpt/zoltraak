# Writing EVM opcodes

Use the [opcode API](README.md#opcode-api) to implement your instruction. Start
with [the path preview tests](tests/opcode.rs), then follow the definitions below.
The Rust examples here are compiled by the EVM crate's documentation tests.

[First opcode](#first-opcode) · [Dispatch and paths](#dispatch-and-paths) · [Memory](#byte-memory) · [Views](#calldata-and-returndata) · [Calls](#call-continuations) · [Control flow](#runner-contract) · [Storage](#registers-and-storage) · [Checklist](#handoff-checklist)

## Scope and status

| Status | What you can rely on |
| --- | --- |
| Runnable | Straight-line and branching components, the resource protocols, multi-ID dispatch, WG1 and WG2. The [two-transaction example](../../examples/evm/program/src/lib.rs#L77) exercises these without an opcode interpreter. |
| Preview | Use [`preview`](../../src/dsl/registry.rs#L563) to inspect one path. [`build`](../../src/dsl/registry.rs#L593) enumerates all paths and produces a separate relation for each. |
| Interface | The [stateless runner](src/block/runner.rs) links the precompile handlers and settles each root frame. The [test runner](tests/common/mod.rs#L31) has synthetic bounds and dispatch targets. |

**For an opcode assignment**, check the [coverage table](HELPERS.md#opcode-coverage),
then implement the instruction and its tests.
Register the assigned byte or range in a preview registry. Use the checked
`Context` helpers for memory, call entry and exits. If a helper is missing,
report the inputs and guarantee you need to the controller team.

### From source to witness

```text
Program + registry → dispatch ID → opcode body with one Context
                                   ├─ stack, byte memory, storage, frame helpers
                                   │  └─ advice + constraints + resource tuples
                                   └─ next / call / create / exit → runner

DSL build → component relations + paths → WG1 records → WG2 witness and images
```

The arrows show dependencies. Inline helpers and decisions stay in the caller.
Dispatch and worker spawns start other components. WG1 selects a path at runtime
and records its component index for WG2.

## First opcode

An opcode consumes one [`Context`](src/hot.rs#L248). The [macro](../../dsl-macros/src/lib.rs#L169)
receives the authenticated registers, binds the opcode to the accepted ID,
runs your body and closes the incoming call with an empty result list.
A [`Handoff`](src/opcode.rs#L91) is the Rust token returned after consuming the cursor.

```rust
use evm::{Context, Handoff, Outcome, Stack, opcode};
use rcs::dsl::build::{component_registry, helpers::wrapping_add};

#[opcode]
pub fn add(mut ctx: Context) -> Handoff {
    if ctx.stack_underflow(2) {
        return ctx.exit(Outcome::Fault);
    }
    let fee = ctx.b.constant(32, &[3]);
    if !ctx.try_charge(fee) {
        return ctx.exit(Outcome::Fault);
    }
    let x = ctx.pop();
    let y = ctx.pop();
    let sum = wrapping_add(ctx.b, x, y);
    ctx.push(sum);
    ctx.next()
}

mod common {
    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/common/mod.rs"));
}

component_registry!(EXAMPLE: [add = 0x01, ...common::RUNNER]);

fn main() {
    let path = EXAMPLE.target(add::ID)
        .preview(&common::Fixture, &[false, false]).unwrap();
    assert_eq!(path.decisions().len(), 2);
}
```

The choices mean sufficient stack, then sufficient gas. For a new integration
test under `component-libraries/evm/tests/`, use `mod common;` in place of the
inline module. Import your handler, register it with [`common::RUNNER`](tests/common/mod.rs#L29)
and put the assertions inside a `#[test]`. This keeps each assignment independent.

The first pop reads the top item. Check operand order for noncommutative operations.
Before pushing, prove that the net stack effect fits 1,024 entries. ADD pops two
and pushes one, so sufficient input height already guarantees space.
For growing instructions like DUP, see the [overflow check](HELPERS.md#guards-and-gas).
[`Stack`](src/memory.rs#L4) also offers `peek` and `replace` with a 10-bit distance
from the top. Its raw bounds checks exclude invalid assignments. A reachable
EVM fault needs an explicit exit path, as above. A Rust assertion checks the constructor
itself. It cannot substitute for an EVM fault or a circuit constraint.

## Dispatch and paths

| Question | Mechanism |
| --- | --- |
| Which operation did the caller request? | [`component_registry!`](../../src/dsl/registry.rs#L660) assigns dispatch IDs. `logic = 0x16..=0x17` routes both bytes to one body. [`id!(logic)`](../../src/dsl/registry.rs#L642) is the primary ID, 0x16. |
| Which instruction is active? | Read `ctx.hot().opcode()` for the authenticated 8-bit opcode. The macro binds it to the accepted ID, including for shared bodies. |
| Which relation checks this execution? | Each complete DAG path describes a conformation. A path can restrict the accepted IDs and choose its own outgoing target. It cannot change the incoming ID. |

The [shared AND/OR body](tests/opcode.rs#L28) checks stack and gas first.
Both faults admit either ID. The success paths branch on the low opcode bit
and admit only AND or only OR. This works because membership was already checked.

Import [`Dag`](../../src/dsl/build/dag.rs#L6) from `rcs::dsl::build`.

- `b.branch(bit)` selects a path and constrains the bit on **both** paths.
  Use it for semantic conditions, including faults.
- `b.decide(hint)` selects a path without asserting the hint. Use it only
  when each path proves its own applicability. A decision emits no call.
- Keep local Rust variables across branches. Early exits need `return`.
  Helpers inline into the caller's decision sequence. Builder loops unroll.
  Prefer [`select`](../../src/dsl/build/helpers/select.rs#L24) when only the data changes.

### Calling a returning helper

Import [`evm::Clock`](src/clock.rs). Both calls allocate one fresh ticket
and [authenticate the reply](CONTROLLER.md#single-use-messages) on channel 2.

| Call | Trailing `wtns_inputs` on step and exit | Use when |
| --- | --- | --- |
| `ctx.call_tail_only(target, &args, widths)` | `64` | Arithmetic, including BitZ multiplications, needs only the ticket. |
| `ctx.call_clocked(target, &args, widths)` | `64, 40` | A helper needs fresh ticks or nested ticketed calls. |

For a fixed layout, derive [`Lanes`](../../src/dsl/README.md#named-call-arguments)
on the argument and result records. Declare the component with
`#[component(wtns_inputs = evm::clocked::<Args>())]` and call it with
`let result: Reply = ctx.call_record(target, args);`. The clock adds the
ticket and step after the fields of `Args`.

Use `let (call, args) = Clocked::receive_record::<Args>(b);` in the
component. Send a record with `call.reply(result.into_lanes())`. When
the loop step and exit take the same record, use
`call.finish_record::<Reply>(again, args, id!(exit))`. This keeps width
lists and positional field indices out of the component body.

The caller can continue with the result. The helper must consume the
ticket exactly once on every path. Get it with `TailOnly::receive(b)` or
`Clocked::receive(b)`, matching the call above.

- `reply([value])` sends the answer to the original caller.
- `forward(id!(other), &args, widths)` finishes by passing the ticket to
  a helper of the same kind. It spends no tick and receives no answer.
- `finish_loop(again, &next, (id!(exit), &args), widths)` forwards to
  the same component or to its exit. Use it for long loops so direct WG1
  reuses the stack frame. Cross-component calls use the Rust stack.

Supply only application data. Both forwarding methods append the protocol
arguments. Keep the same result widths throughout. Use `return` when
finishing a path early.

This example computes one or more repeated squares modulo 2²⁵⁶.
Register `square_step`, `square_done` and `mul256` under distinct IDs above 255.

```rust
use evm::{Clock, Context, TailOnly};
use rcs::dsl::build::{
    AffineUN as Wire, Builder, CallConvention, component, custom::mul256, id,
    helpers::{checked_sub, overflowing_sub}, primitives::not,
};

fn squares(ctx: &mut Context<impl CallConvention>, x: Wire, count: Wire) -> Wire {
    let [result] = ctx.call_tail_only(id!(square_step), &[x, count], [256]);
    result
}

#[component(wtns_inputs = [256, 8, 64])]
fn square_step(b: &mut Builder) {
    let x = b.wtns_input(0);
    let count = b.wtns_input(1);
    let one = b.constant(8, &[1]);
    let left = checked_sub(b, count, one);
    let (_, empty) = overflowing_sub(b, left, one);
    let again = b.apply(not, empty);
    let y = b.mul256(id!(mul256), x, x).0;
    TailOnly::receive(b).finish_loop(again, &[y, left], (id!(square_done), &[y]), [256]);
}

#[component(wtns_inputs = [256, 64])]
fn square_done(b: &mut Builder) {
    let y = b.wtns_input(0);
    TailOnly::receive(b).reply([y]);
}
```

For a helper that borrows the clock, use `Clocked::receive(b)` and the
same three terminal methods. If an outer loop resumes after a nested
ticketed call, make the outer loop clocked. The inner loop can still use
`TailOnly` when it needs no ticks. See the [nested example](../../tests/wg1/loops.rs).

### EXP loop

[EXP](src/opcodes/arithmetic.rs) uses the same leading-zero count for gas
and for aligning the exponent. The leading one seeds the accumulator with
the base. Exponents zero and one go directly to the exit with one and the
base respectively. All paths use one ticket and one reply.

Each loop row contains one BitZ multiplication. Its nine-bit counter equals
twice the number of remaining squares plus a pending multiply bit. An even
counter selects a square and consumes the next exponent bit, most significant
first. A set bit schedules a multiply by the base on the next row. A clear
bit skips that row. An odd counter selects the pending multiply without
consuming another bit. Every step decreases the counter by one or two, and
the exit checks that it reached zero.

The step and exit accept identical tuples. The loop changes only the target
ID when forwarding the final state. The reply carries the original ticket,
its low 40 bits and the result. The [word harness](../../examples/evm_words/program/src/lib.rs)
runs this loop through direct WG1. See [proof tests](../../examples/evm_words/tests/bitz.rs)
for full-width cases, multiplication counts and changes to public results.

## Byte memory

Use byte addresses from the stack directly. The [byte helpers](src/bytes.rs)
take 256-bit offsets, lengths and stack values. They charge **memory expansion only**.
The instruction owns base gas and other dynamic charges.

| Method | Success | Failure |
| --- | --- | --- |
| [`try_memory_range(offset, len)`](src/bytes.rs#L223) | `Some(MemoryRange)` with `offset()` and `byte_len()` in bytes, both 256 bits | `None` |
| [`try_mload(offset)`](src/bytes/read.rs#L262) | `Some(word)` in stack byte order | `None` |
| [`try_mload_words::<N>(offset)`](src/bytes/read.rs#L267) | `Some([Wire; N])` in stack byte order | `None` |
| [`try_mstore(offset, value)`](src/bytes/write.rs#L32) | Writes 32 bytes, returns `true` | `false` |
| [`try_mstore_words(offset, words)`](src/bytes/write.rs#L39) | Writes an array of stack words in order, returns `true` | `false` |
| [`try_mstore8(offset, value)`](src/bytes/write.rs#L82) | Writes the low byte, returns `true` | `false` |

```rust
use evm::{Context, Handoff, Outcome, Stack, opcode};

#[opcode]
pub fn mload(mut ctx: Context) -> Handoff {
    let fee = ctx.b.constant(32, &[3]);
    if ctx.stack_underflow(1) || !ctx.try_charge(fee) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let Some(value) = ctx.try_mload(offset) else {
        return ctx.exit(Outcome::Fault);
    };
    ctx.push(value);
    ctx.next()
}
```

This example shows the public stack operations. The built-in MLOAD and
CALLDATALOAD replace the offset in its stack slot with a single scratch
access. They pop before reading the backing store and restore the original
height on success. If memory expansion fails, MLOAD leaves the height
decremented and closes the access with the original offset.

For [MSTORE and MSTORE8](tests/opcode.rs#L72), pop the offset first, then
the value. Exit with `Outcome::Fault` on `false`. A failed range check leaves
gas and extent as they were on entry to the helper and does no RAM access.
It does not refund earlier charges or undo previous stack operations.

The helper checks the full sum and rounding before accepting a 21-bit extent.
It expands to `max(old_words, ceil(end / 32))` and charges the difference in
[`3w + floor(w² / 512)`](src/memory.rs#L323) using 34-bit arithmetic.
A zero-length request ignores even a maximal offset and yields the empty range at zero.

For a fixed positive width the helper checks that `offset + bytes + 31`
fits in 26 bits and shifts it right by five to get the required word count.
For a variable width it checks the high bits of both operands and the carries
from addition and rounding. Only a zero length permits a high offset.

All these accesses skip the fee for an already paid range. For an increase
of one through four words, let `d = new - old`. The identity
`new² = old² + d × (old + new)` gives the exact charge
`floor(((old² mod 512) + d × (old + new + 1536)) / 512)`. Keeping the old
remainder accounts for every change in the rounded quadratic cost. Only
the low byte of the old word count affects that remainder. Both word counts
still contribute their full width to the product.

Larger increases subtract the two rounded quadratic costs and add `3d`.
Both paths check the gas balance at 34 bits. For each of the three pricing
cases, MLOAD has one aligned path and two unaligned paths, split by the top
bit of the byte lane. That gives nine successful paths. MSTORE has six,
one per pricing case and alignment. MSTORE8 has three because it always
updates a single word.

CALL, CALLCODE, DELEGATECALL and STATICCALL check their input and output
ranges independently. They use a shared component to price the farther
rounded end once. For consecutive extents a ≤ b ≤ c the two charges add
up to C(c) − C(a), including at a rounding boundary. The caller commits
the new extent and balance only if both ranges are valid and affordable.
This keeps the three pricing paths independent of the call dispatch paths.

For example, a 32-byte store at offset 31 writes byte 31 of word 0 and bytes
0 through 30 of word 1. Both updates preserve the other bytes. At offset 32
there is only one write. Within a RAM word the lowest address occupies the low
8 bits. The helpers convert to and from big-endian stack integers.
See [memory semantics in the Yellow Paper](https://ethereum.github.io/yellowpaper/paper.pdf#page=35).

## Calldata and returndata

The [views](src/bytes.rs#L345) borrow the cursor so it cannot change frames
under a live view. Prepare any constants before borrowing. `byte_len()` returns
a stack-width wire. Offsets are relative to the view, in bytes.

- [`ctx.calldata()`](src/bytes.rs#L411) returns a `ByteView`.
  `load_padded(offset)` returns 32 bytes with missing bytes zeroed on the right.
  A start beyond the buffer produces zero without a backing read.
- [`ctx.returndata()`](src/bytes.rs#L417) returns `ReturnData`.
  [`try_slice(offset, len)`](src/bytes.rs#L444) checks the **entire** requested
  source interval without wrapping. On failure the opcode must fault. On success,
  [`load_padded`](src/bytes.rs#L476) reads relative to the checked slice.
  A zero-length slice at the end succeeds and one byte beyond fails.
  See [EIP-211](https://eips.ethereum.org/EIPS/eip-211).

```rust
use evm::{Context, OpcodeRunner};
use rcs::dsl::build::AffineUN as Wire;

fn first_return_word(
    ctx: &mut Context<impl OpcodeRunner>, offset: Wire, length: Wire,
) -> Option<Wire> {
    let zero = ctx.b.constant(256, &[0; 4]);
    let mut bytes = ctx.returndata().try_slice(offset, length)?;
    Some(bytes.load_padded(zero))
}
```

CALL return copying is automatic. For a fixed-size transfer, choose 1–255
words at build time. Each RAM operation checks expansion once. An unaligned
four-word operation touches five backing words. The store preserves the
untouched bytes of the first and last words.

```rust
use evm::{Context, OpcodeRunner};
use rcs::dsl::build::AffineUN as Wire;

// The caller charges the opcode cost and faults on failure.
fn copy_128(ctx: &mut Context<impl OpcodeRunner>, dst: Wire, src: Wire) -> bool {
    let data = ctx.calldata().load_words_padded::<4>(src);
    ctx.try_mstore_words(dst, data)
}
```

[`load_words_padded`](src/bytes/read.rs#L304) returns stack words in increasing
address order. [`read_bytes(offset, 17)`](src/bytes/read.rs#L286) returns a
136-bit wire with the first byte low. Both pad missing bytes on the right and
work on calldata or a checked return slice. Use the raw form for 1–8160 bytes.

Alignment is relative to the backing store. A complete aligned word needs a
single read. A complete unaligned word uses two reads and a shift. A short
window also masks the last word, since parent RAM or the transaction envelope
may contain unrelated bytes immediately after the slice. Aligned prefixes
skip the shift after masking. When a word access needs a shift, its top
lane bit selects between offsets 0–15 and 16–31. Both paths select the
remaining four bits in the circuit. If a masked prefix already fits in
the result width and starts in lanes 16–31, the shift drops 16 bytes
first. The caller restores the result width by appending zeroes.

### Copying a runtime byte range

The [shared copy handler](src/opcodes/mod.rs) accepts CALLDATACOPY (0x37),
CODECOPY (0x39), RETURNDATACOPY (0x3e) and MCOPY (0x5e). It charges three gas
and pops destination, source and length in that order. Charging three gas per
started word checks all 256 bits of the length. A 32-bit balance buys fewer
than 2³² words, so a paid length fits in 37 bits. The handler carries those
bits into the [copy helper](src/bytes/copy.rs), which still checks the
26-bit memory limit and charges for expansion once. Source offsets keep
their full width. Any failure faults.

The standalone MCOPY path can also pass the original length.

```rust
use evm::{Context, Handoff, Outcome, Stack, opcode};

#[opcode]
pub fn mcopy(mut ctx: Context) -> Handoff {
    let fee = ctx.b.constant(32, &[3]);
    if ctx.stack_underflow(3) || !ctx.try_charge(fee) {
        return ctx.exit(Outcome::Fault);
    }
    let dst = ctx.pop();
    let src = ctx.pop();
    let len = ctx.pop();
    if !ctx.try_charge_words(len, 3) || !ctx.try_mcopy(dst, src, len) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}
```

For other sources replace the second call with one of the following.

| Source | Method | End of source |
| --- | --- | --- |
| Calldata | `ctx.calldata().try_copy_to_memory(dst, src, len)` | Pad with zeroes |
| Returndata | `ctx.returndata().try_copy_to_memory(dst, src, len)` | Fault, even for an empty slice starting past the end |
| Published ROM | `ctx.rom_view(image, size).try_copy_to_memory(dst, src, len)` | Pad with zeroes. The runner authenticates the image and size. |

MCOPY expands through the larger endpoint and copies backwards when the
destination starts higher. Both directions read the entire chunk before
writing. Equal addresses still pay for expansion, then skip the transfer.
For a nonempty range the larger address must fit in 26 bits. This also
bounds the smaller address, so comparing their low 26 bits suffices.

A zero-length copy issues no worker call. An empty range needs zero words,
so either expansion path proves a nonzero length. Copies into prepaid
memory reuse the length check from the range calculation.

For an aligned destination the worker stores four whole words or one
whole word when possible. For an unaligned destination
it copies up to the next word boundary. When at most
32 bytes remain, one step can finish both destination words. It gathers up
to two source words, aligns the bytes once and masks each write separately.
When all requested bytes are present, the write masks suffice. If a fragment
extends beyond the authenticated calldata slice, a separate mask zeroes the
missing bytes even when the rest of the backing word is nonzero.

Register the workers separately from the opcode bytes. CODECOPY reads
the sealed image with `image_step`. The raw catalogue uses `rom_step`.
The transaction engine uses `frame_step` for parent calldata and child
returndata. Its call carries the source depth and memory handle alongside
the byte interval. Osaka omits the generic return worker. Runners using
the complete set need seven free IDs above 255.

```rust
use evm::bytes::copy::{
    mcopy_step, calldata_step, returndata_step, rom_step, copy_done, image_step, frame_step,
};
use rcs::dsl::build::component_registry;
component_registry!(COPY_WORKERS: [
    mcopy_step = 270, calldata_step = 271, returndata_step = 272,
    rom_step = 273, copy_done = 274, image_step = 275, frame_step = 276,
]);
```

The [path checks](tests/copies.rs) use the unpinned `...evm::COPIES` bundle
in an isolated registry.

### Returning a slice

```rust
use evm::{Context, Handoff, Outcome, Stack, opcode};

#[opcode]
pub fn revert(mut ctx: Context) -> Handoff {
    if ctx.stack_underflow(2) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let length = ctx.pop();
    ctx.revert(offset, length)
}
```

[`ctx.return_bytes` and `ctx.revert`](src/opcode.rs#L150) pay for expansion
and pass the exact checked range to the runner. Unaffordable output becomes a
fault. Revert preserves unspent gas and the selected bytes while undoing writes.
See [EIP-140](https://eips.ethereum.org/EIPS/eip-140).

## Call continuations

The [message handlers](src/opcodes/message.rs) check the caller's two
memory windows, pay for destination access and at most one delegation,
then cap the requested 256-bit gas amount. A [gas quote](src/opcodes/gas.rs)
separates the caller debit from the child grant. A value-bearing CALL or
CALLCODE adds a 2300 stipend to the grant. On balance or depth failure the
caller receives the grant back and continues with an empty return buffer.

Keep the PC at the calling instruction. `ctx.enter_call` saves PC + 1 and
establishes the checkpoint. Only then transfer value for a nonzero CALL
between distinct accounts. Empty code succeeds through the normal child
exit. Direct precompiles use [runner IDs](CALL_HANDOFF.md#precompile-dispatch-contract)
and ordinary bytecode starts at PC zero. Delegating to a precompile selects
empty code, even though a direct DELEGATECALL to that address runs the handler.

The [creation handlers](src/opcodes/creation.rs) seal the paid init slice.
Use the creator's old nonce for CREATE or the salt and init digest for
CREATE2. Warmth and the creator increment precede the collision check.
`ctx.enter_create` starts the child with empty calldata. Initialization,
[storage reset](../../docs/review/evm-state.md#creation-and-storage-reset)
and deposit all belong to the child journal. On exit use the shared callback.

```rust
use evm::{Context, MemoryRange, OpcodeRunner, Outcome};

fn exit<C: OpcodeRunner>(ctx: Context<C>, outcome: Outcome, output: Option<MemoryRange>,
                         root: impl FnOnce(Context<C>, Outcome, Option<MemoryRange>)) {
    ctx.finish_frame(outcome, output, root, Context::deposit_code);
}
```

Use `ctx.call_without_child(false)` and then `ctx.next()` on a proved early
failure. This clears the previous buffer and pushes zero.

The controller uses the [frame key](CONTROLLER.md#how-hot-finds-a-frame) to bind the
parent, input window, output destination and return policy. On return the
controller restores the parent and refunds the remaining child gas except on
fault. Revert and fault undo journaled writes. The controller copies the
prefix that fits and preserves the remaining bytes in the destination.
The controller advances the parent PC and pushes the result exactly once.

| Child outcome | Stack result | Returndata | Parent RAM |
| --- | --- | --- | --- |
| CALL success | 1 | All returned bytes | Copy the prefix that fits |
| CALL revert | 0 | All revert bytes | Copy the prefix that fits |
| CREATE success | Created account | Empty | Unchanged |
| CREATE revert | 0 | All revert bytes | Unchanged |
| Fault | 0 | Empty | Unchanged |

Even a zero-length destination keeps the complete CALL result per
[EIP-211](https://eips.ethereum.org/EIPS/eip-211).

## Runner contract

Use `ctx.next()` for single-byte fallthrough. For PUSH, pass the PC after the
immediate to `ctx.next_at(pc)`. For a taken jump, prove that the destination
fits in 32 bits and names a valid JUMPDEST. The runner fetches at the exact
PC you supply. See [control transfers](src/opcode.rs#L133). Use the
[code reader hooks](HELPERS.md#code-and-environment) for PUSH data and
destination checks.

Use `ctx.exit(outcome)` for an empty result or [return a slice](#returning-a-slice).
The [runner](CONTROLLER.md#runner-contract) handles the difference between
resuming a parent and settling a transaction.

## Registers and storage

Read [`ctx.hot()`](src/hot.rs#L254) for registers. Import `evm::Frames` to use
`ctx.frame_info()` for the executing account, caller and value. For a slot use
[`Table::Storage.at(account, index)`](src/storage.rs#L62) or the corresponding
`Account` or `Transient` table. The account is 160 bits and the index is 256 bits.
Import `evm::Kv` for `ctx.get(slot)` and `ctx.set(slot, value)`. Check static
restrictions and charge gas first. The controller journals writes.

Use `ctx.frame_account()` to read just the storage owner, including under DELEGATECALL.
Both handlers check stack depth before touching a slot. Pricing uses [the gas helpers](src/opcodes/gas.rs).

- [**SLOAD**](src/opcodes/mod.rs#L426) gets `warm = ctx.touch_slot(owner, index)`, charges
  `gas::sload(ctx.b, warm)` via `ctx.try_charge`, then reads and pushes the word.
- [**SSTORE**](src/opcodes/mod.rs#L438) faults in a static frame or when `gas::below_sstore_sentry`
  reports at most 2,300 gas, even for an unchanged value. Check both before
  touching the slot. Then price the write as follows.

```rust
# use evm::{Context, Handoff, Kv, OpcodeRunner, Outcome, Table, opcodes::gas};
# use rcs::dsl::build::AffineUN as Wire;
# fn write<C: OpcodeRunner>(mut ctx: Context<C>, owner: Wire, index: Wire, new: Wire) -> Handoff {
let warm = ctx.touch_slot(owner, index);
let (original, current) = ctx.storage_values(owner, index);
let (fee, delta) = gas::sstore(ctx.b, original, current, new, warm);
if !ctx.try_charge(fee) {
    return ctx.exit(Outcome::Fault);
}
ctx.set(Table::Storage.at(owner, index), new);
ctx.adjust_refund(delta);
# ctx.next()
# }
```

For either instruction, a failed charge exits with `Outcome::Fault`. The
controller unwinds the touch with the frame. A child may spend a parent's
refund credit. The [journal](HELPERS.md#accounts-and-storage) restores the
previous counter if that child later reverts.

## DSL reference

- [`AffineUN`](../../src/dsl/build/mod.rs#L87) is an affine expression with a build-time width. A `Val` can carry private advice. [`to_wtns`](../../src/dsl/build/mod.rs#L300) materializes a witness. It does not prove the advised value is correct.
- [`b.apply`](../../src/dsl/build/mod.rs#L389) applies an affine helper. [`split` and `join`](../../src/dsl/build/primitives.rs#L25) put low bits first. Use [integer helpers](../../src/dsl/build/helpers/mod.rs#L104) for carries, borrow and wrapping arithmetic. [`b.and` and `b.assert_and`](../../src/dsl/build/mod.rs#L476) compute or constrain a product.

## Handoff checklist

1. Identify the assigned opcode bytes, fork assumptions, operand order, stack effect, gas, state changes, next PC and every fault.
2. Implement the body and register its IDs once. Reserve non-opcode IDs for continuations. Include the affected helpers in review.
3. Preview every reachable path, including failures. Check actual IDs, consumed and emitted tuples, widths and the decision order. The [preview fixture](tests/opcode.rs#L118) checks MLOAD with these exact choices, where T means true and F means false.

| Path | Decisions in order | RAM words read |
| --- | --- | ---: |
| Stack underflow | T | 0 |
| Base gas short | F T | 0 |
| Address out of range | F F F | 0 |
| Already paid, aligned | F F T F T | 1 |
| Already paid, unaligned | F F T F F H | 2 |
| Expansion gas short | F F T T S T | 0 |
| Expansion paid, aligned | F F T T S F T | 1 |
| Expansion paid, unaligned | F F T T S F F H | 2 |

S is true for growth of one through four words. H is true for byte lanes 16–31.

4. For memory changes, cover offsets 0, 1, 31 and 32, a high nonzero limb, overflow, zero length, exact gas and one less. Check adjacent bytes and both sides of any slice boundary.
5. Run the focused checks from the repository root. Report which paths were previewed and which were executed. Previewing a path checks construction only. Witness execution and constraint validation are separate checks.

```sh
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml
cargo test --locked --no-default-features --test dag --test dispatch
```

For changes to the controller itself, follow the [controller checks](CONTROLLER.md#running-the-two-transaction-example).

## Osaka registry checks

The [opcode registry](src/opcodes/mod.rs) reserves the actual instruction bytes.
All 149 non-INVALID instructions have handlers. The 106 unassigned Osaka
bytes and INVALID share one fault body.
Use [`evm::EXECUTION`](src/lib.rs) in a bytecode runner. It includes the
opcode registry, resource and [copy workers](#copying-a-runtime-byte-range),
code loading and closure, log data, EXP, Keccak, BitZ and all 18
[precompile handlers](CONTROLLER.md#precompile-handlers). The registry
assigns free IDs above 255 to helpers. The runner supplies its root and
settlement.

```rust
use rcs::dsl::build::component_registry;
component_registry!(WITH_STATE: [...evm::EXECUTION, ...evm::trie::TRIE]);
```

Enable the `bitz` feature of `rcs` for programs proving these multiplications.
Compose this bundle with the runner's entries and handlers. At block end,
[close the code histories](CONTROLLER.md#code-loading-and-dispatch) once.
For transaction runners this includes the instruction ROM. The [registry tests](tests/osaka.rs)
exercise linking and witness emission with observation handlers for previews.
EXP and the copy opcodes use returning helpers within branching components.
The runner supplies the root transaction's calldata bounds and words.

The three-gas binary group shares one underflow path and one gas failure
path. Only a successful instruction needs to distinguish the operation.
The decision tree examines bits that separate the remaining candidates.
The selected leaf constrains the full opcode byte. A wrong hint cannot change
the instruction. DUP and SWAP each use one relation per outcome for all
sixteen depths. Their low nibble supplies the stack distance. Byte memory
and calldata add the controller's own decisions to the path.

PUSH1–PUSH32 share one handler. The selected width fixes the byte window
and PC increment, even at a truncated payload. JUMPI pops the destination
and condition before checking the condition. Only a taken branch reads the
destination mask. CODECOPY uses the same copy fees and expansion checks
as CALLDATACOPY, with the code length obtained from the seal.

Run the [path tests](tests/osaka.rs) and the separate direct WG1
[word circuit tests](../../examples/evm_words/tests/words.rs) from the repository root.

```sh
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml --test osaka --test copies
cargo xtask codegen evm_words
cargo test --locked --release --manifest-path examples/evm_words/Cargo.toml --features proof
```

The word harness runs the arithmetic through WG1, WG2 and local constraint
checks against a native integer implementation. It exercises the actual
DUP and SWAP operand checks and call receipts at every opcode byte. The
[storage tests](../../examples/evm_words/tests/storage.rs) supply original,
current and new values directly to check the charges and signed refund
adjustments. The [controller tests](../../examples/evm/tests/context.rs)
exercise the slot histories, nested rollback and final refund cap.
The registry tests preview complete paths, including helper branches.
Use `build` to compile all paths and `preview` to inspect just one.

### Running account opcodes

The [account runner](../../examples/evm_accounts/program/src/lib.rs) executes
BALANCE, SELFBALANCE, EXTCODESIZE, EXTCODEHASH, EXTCODECOPY and the twelve
[environment instructions](src/opcodes/environment.rs) in a static frame.
The writable fixture executes one LOG0–LOG4 and exposes its receipt, with
up to 96 bytes of data. This bound applies only to the fixture. Separate
tests check child success followed by parent revert and sibling RAM reuse.
It takes a public account catalogue and program digest, with fixed block
and transaction fields for the [boundary tests](../../examples/evm_accounts/tests/accounts.rs). The tests
provide the matching bytecode and check final gas, stack height, top word,
memory extent and the first six words of memory on success.

BALANCE, EXTCODESIZE and EXTCODEHASH share stack and access checks.
EXTCODECOPY charges account access even for an empty copy. For a nonempty
copy it charges per word and expands memory before requesting any code.
The image worker zero-fills past the end. All three EXTCODE instructions
observe the stored [delegation indicator](https://eips.ethereum.org/EIPS/eip-7702#semantics)
when one is present.

Run the [tests](../../examples/evm_accounts/tests/accounts.rs) from the
repository root. A separate entry executes SELFDESTRUCT followed by INVALID
to check that success halts. It binds both parties' final account fields.
The proof feature covers EXTCODECOPY, LOG4 and SELFDESTRUCT. Changing a
copied byte, a receipt data byte or the final presence bit must invalidate
verification.

```sh
cargo xtask codegen evm_accounts
cargo test --locked --release --manifest-path examples/evm_accounts/Cargo.toml --features proof --test accounts
```
