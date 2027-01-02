# Implementing EVM opcodes

An opcode takes one `Context` and returns one `Handoff` on every path.
Implement the instruction's stack effects, gas rules, state changes and faults.
The controller handles memory alignment, frame changes and return copying.

See the [Osaka registry](src/opcodes/mod.rs) for implemented instructions,
the [path tests](tests/osaka.rs) for all assigned bytes, the
[word tests](../../examples/evm_words/tests/words.rs) for generated arithmetic
and the [account runner](OPCODES.md#running-account-opcodes) for execution
from sealed bytecode.
The registry covers all 256 bytes, including INVALID and the unassigned
bytes. Import [`evm::EXECUTION`](OPCODES.md#osaka-registry-checks) to link
them with their workers and the [18 precompiles](CONTROLLER.md#precompile-handlers).
The [stateless block example](../../docs/review/evm-block.md) runs signed
transactions and system calls, then checks the commitments in the child header.

Check the [opcode coverage](HELPERS.md#opcode-coverage)
when reviewing a handler. Start with the [worked ADD example](OPCODES.md#first-opcode).
Use [the handoff checklist](OPCODES.md#handoff-checklist) before submitting an opcode.
See [code publication and fetch](CONTROLLER.md#code-loading-and-dispatch) and the
[Keccak fixtures](../../examples/evm_code/tests/code.rs).
See the [CALL and CREATE handlers](OPCODES.md#call-continuations) and the [precompile dispatch contract](CALL_HANDOFF.md#precompile-dispatch-contract).
The [precompile guide](CONTROLLER.md#precompile-handlers) lists the available
handlers and how to exercise them in a real child frame.

```rust
use evm::{Context, Handoff, Outcome, Stack, opcode};

#[opcode]
pub fn mstore8(mut ctx: Context) -> Handoff {
    let fee = ctx.b.constant(32, &[3]);
    if ctx.stack_underflow(2) || !ctx.try_charge(fee) {
        return ctx.exit(Outcome::Fault);
    }
    let offset = ctx.pop();
    let value = ctx.pop();
    if !ctx.try_mstore8(offset, value) {
        return ctx.exit(Outcome::Fault);
    }
    ctx.next()
}
```

## Working with fixed-width values

`Bits<N>` is the DSL's `AffineU<N>` handle. Use it for fixed-width fields
and arithmetic. Convert an incoming dynamic lane with `b.typed::<N>(lane)`.
Use `.untyped()` for mixed-width calls and channels. These conversions
check the program at build time. A checked narrowing additionally constrains
the witness. For example, `fee.checked_narrow::<32>(b)` proves that a fee
fits in the gas counter. Use `fee.low::<32>(b)` only when truncation is
intended or the discarded bits have already been checked.

Memory sizes have several distinct widths. A positive per-word charge
proves a byte count fits in 37 bits. Expansion still checks the 26-bit
byte limit and rounds to a 21-bit word count. The full fee needs 34 bits
until the gas check. Straight-line quotes use the difference of two total
costs. The runner keeps separate paths for no growth, one to four extra
words and larger increases.

## Opcode API

| Task | Use |
| --- | --- |
| Read registers or account details | [`ctx.hot()`](src/hot.rs#L254), [`ctx.frame_info()`](src/frames.rs#L75) |
| Check operands and gas | [`ctx.stack_underflow(n)`, `ctx.try_charge(fee)`](src/opcode.rs#L109) |
| Access the [stack](src/memory.rs#L4) | `pop`, `push`, `peek`, `replace` |
| Access [memory by byte offset](OPCODES.md#byte-memory) | `try_mload`, `try_mstore`, `try_mstore8`, `try_mload_words`, `try_mstore_words`, `try_memory_range`. These charge expansion. |
| [Copy a runtime byte range](OPCODES.md#copying-a-runtime-byte-range) | Charge `ctx.try_charge_words(len, 3)` and use `ctx.try_mcopy(dst, src, len)` or `view.try_copy_to_memory(dst, src, len)`. |
| Hash a paid range | [`ctx.keccak256(range)`](HELPERS.md#hashing-and-logs) |
| Emit a log | [`ctx.emit_log(range, topics)`](HELPERS.md#hashing-and-logs) after charging for topics, data and memory |
| End a writable frame with SELFDESTRUCT | [`ctx.selfdestruct(beneficiary)`](HELPERS.md#accounts-and-storage), then exit with success or fault |
| Read [sealed code](HELPERS.md#code-and-environment) | `ctx.code_size()`, `ctx.push_immediate(n)`, `ctx.try_jumpdest(dst)`, `ctx.code_view(image)` |
| Read [input or return bytes](OPCODES.md#calldata-and-returndata) | `ctx.calldata().load_padded(offset)`, `ctx.returndata().try_slice(offset, len)` |
| Access [storage](OPCODES.md#registers-and-storage) | `ctx.touch_slot(owner, index)`, `ctx.get(slot)`. For SSTORE use `ctx.storage_values(owner, index)`, charge gas, then `ctx.set(slot, value)` and `ctx.adjust_refund(delta)`. |
| [Call a returning helper](OPCODES.md#calling-a-returning-helper) | Import `evm::Clock` for `ctx.call_tail_only` or `ctx.call_clocked`. See the [EXP loop](OPCODES.md#exp-loop). |
| Choose a [constrained path](OPCODES.md#dispatch-and-paths) | `ctx.b.branch(bit)` |
| Advance or jump | `ctx.next()`, `ctx.next_at(verified_pc)` |
| [Call or create](OPCODES.md#call-continuations) | `ctx.call(code, gas, info, input, output)`, `ctx.create(code, gas, info)` |
| [Leave the frame](OPCODES.md#returning-a-slice) | `ctx.exit(outcome)`, `ctx.return_bytes(offset, len)`, `ctx.revert(offset, len)` |

Import `evm::Stack` for stack operations, `evm::Frames` for `frame_info`,
`evm::Kv` for storage and `rcs::dsl::build::Dag` for `branch`.

For calls, keep the PC at the calling instruction. The controller saves PC + 1,
starts the child at PC zero and pushes the result on return. Use the
[split entry methods](OPCODES.md#call-continuations) when value transfer
or initialization must run inside the child checkpoint before fetch.

**Missing a helper?** Check the [shared interfaces](HELPERS.md) and report
any missing guarantee. The controller team owns memory alignment, bulk
copies, frame bookkeeping and channel tuples.

The [opcode tests](tests/opcode.rs) preview individual paths and generate both
witness passes for the fixture registry. The [controller example](CONTROLLER.md#running-the-two-transaction-example)
runs through witness generation and proving.

For runner and resource maintainers, see the [controller guide](CONTROLLER.md).

## Check circuit area without building a block witness

Run from the repository root. The first command builds the block circuit
and writes one row per path. The second checks byte windows, copy workers
and instruction handlers. Neither command needs generated block witnesses.

```sh
cargo run --locked --manifest-path component-libraries/evm/Cargo.toml \
    --example area > area.csv
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml \
    --test bytes --test copies --test opcode --test osaka
```

Match rows by component and decision sequence (`T` or `F`) while the
decisions have the same meaning. Dense IDs can move when a path is added.
The Boolean, field and witness widths include slot padding.
Tuple widths count both sides of the permutation. Each tuple is rounded
separately for `tuple_words`.
`frame_words` counts 64-bit words emitted by the second witness pass.
Backend gadgets have their own internal costs. In particular, the packer
adds a private Keccak midpoint after the frame is written.

For a block estimate, weight each path by its invocation count and check
whether the packed length crosses a power of two. Regenerate the block
witnesses before measuring a changed program or using it for proofs.
