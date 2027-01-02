# EVM controller and runner

This guide covers program integration and the resource protocols. For opcode
bodies, use the [opcode API](README.md#opcode-api) and [worked examples](OPCODES.md).
See [shared helpers](HELPERS.md) for opcode-specific review points.

The DSL [call convention](src/lib.rs#L104) authenticates component dispatch.
The [EVM call protocol](src/calls.rs) suspends and restores an EVM frame,
including its gas, stack, byte views and continuation. One EVM frame can
span many component dispatches.

For trie-backed persistent histories, use the [paired state walker](../../docs/review/evm-state.md)
in place of the manual slot openings and closures in the example below.

## Building a program

1. Register `evm::RESOURCES` alongside the program components. Use `Evm`
   as the DSL configuration and `Coordinator` as WG1 state, or supply
   compatible call tags and `EvmState` with 64-bit dispatch IDs.
2. For a [block proof](../../docs/review/evm-state.md), seed `trie::Proof`
   before WG1 and register `TRIE`, `IMAGES`, `HASHING` and Keccak.
   For a fixed test catalogue, open original storage, account fields and
   then fresh storage in that order. Sort by address and index within a
   table. Include the zero reset marker at account index 4 for storage
   owners. The two boundary methods must never open the same history.
3. Call `Context::begin` with a unique increasing nonzero transaction ordinal,
   an image ID, gas and `FrameInfo`. The caller constrains the ordinals.
   Read registers with `ctx.hot()`.
4. For a bytecode runner, fetch the first instruction through `OpcodeRunner::next_at`.
   Delegate `OpcodeRunner::exit` to `ctx.finish_frame` with the two handlers below.
   The example uses the straight-line pairs in the table.
5. At the root, bind the transaction output, then [settle](#runner-contract)
   to close local histories and return gas. At block end authenticate the
   trie and [close code histories](#code-loading-and-dispatch) once. A fixed
   catalogue uses `Boundary` to close its own keys and ROM words.

## Choosing a frame protocol

| Caller | Entry | Return |
| --- | --- | --- |
| Opcode | `enter_call` or `enter_create`, then child effects and fetch or handoff | The runner delegates to `finish_frame`, which selects the saved policy and fetches the parent at its saved PC. |
| Straight-line component | `enter_call` or `enter_create` | Use the matching `leave_call` or `leave_create` and continue with the restored cursor. Handle code deposit before a successful `leave_create`. |
| Custom frame protocol | `enter` saves the current instruction. Set the continuation explicitly before entry. | `leave` restores the parent. The surrounding component supplies its own result and byte semantics. |

The saved policy is constrained. Mixing entry and return protocols fails
the relation. [The example](../../examples/evm/program/src/lib.rs#L139) uses
[`paid_range`](src/bytes.rs#L207) for ranges within an already paid extent.

A manual component transfers control with `ctx.dispatch(id!(next))` for a fixed
destination or `ctx.dispatch_opcode()` for the current instruction byte. Declare
the receiver with `#[component(wtns_inputs = evm::HOT_WIDTHS)]`, recover the
cursor with `Context::receive(b)` and finish with `b.wtns_return([])`.
The opcode macro handles receipt and return for opcode bodies.

## Runner contract

The program supplies external transaction input and root settlement.
Use `evm::impl_evm_config!(Runner);` on your own runner type, as in the
[fixture](tests/common/mod.rs#L6). This implements [`Config`](../../src/dsl/build/mod.rs#L69)
and [`CallConvention`](../../src/dsl/build/program.rs#L34) with the EVM's
64-bit dispatch IDs and its tuple order of tag, target, arguments and results.
Implement [`OpcodeRunner`](src/opcode.rs#L10) for the continuation hooks, or
`TransactionRunner` for the signed transaction engine. See the runner hooks in
[component-libraries/evm/src/opcode.rs:8-80](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/opcode.rs#L8-L80) and the transaction engine overrides in
[component-libraries/evm/src/transaction/engine.rs:234-261](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/transaction/engine.rs#L234-L261).

| Hook | Required behavior |
| --- | --- |
| `precompile_id(b, which)` | Map each Osaka precompile address to a distinct handler ID above 255. |
| `next_at(ctx, pc)` | Fetch the instruction at the supplied 32-bit byte PC in the current image. Sequential fetch past the end gives STOP. |
| `execute_push(ctx)` | Handle a direct dispatch of PUSH1 through PUSH32. The default reads the immediate from code. The transaction engine reuses its instruction fetch at the same PC. |
| `taken_jump(ctx, dst)` | Validate the full destination and execute JUMPDEST, or fault. An untaken JUMPI skips this hook. |
| `exit(ctx, outcome, output)` | Delegate to `ctx.finish_frame` with root settlement and code deposit handlers. Resume the parent at its saved PC. |
| `data_bounds(ctx, kind)` | Authenticate the byte base and length, both 32 bits. Root calldata defaults to empty. Override this and `data_word` together for transaction input. |
| `data_word(ctx, kind, index)` | Read the same source at an absolute 32-bit word index. The default reads parent or child RAM. |
| `data_window(ctx, kind)` | Optionally resolve the source and bounds together for CALLDATALOAD, CALLDATACOPY and RETURNDATACOPY. The default delegates to `data_bounds` and `data_word`. |

Keep all three data hooks stack-neutral. CALLDATALOAD writes its result
into the offset slot after reading the buffer, so that slot is reserved
throughout the read. Use local wires for temporary values.

The transaction engine takes the RAM handle and byte range from one frame
read. For signed root input, Osaka uses `TransactionRunner::root_window`
to select the raw ROM image containing the transaction. A custom runner
can keep its `root_word` hook unchanged. Only return `DataWindow::rom` if
the image and interval are authenticated and its words agree with that hook.
Precompiles and size queries continue to use the ordinary byte views.

`ctx.next()` adds one before calling the runner. A successful PUSH advances
by one plus its declared immediate width. `ctx.handoff(id!(name))` transfers
to a named continuation. `ctx.exit(outcome)` sends no bytes.
See [component-libraries/evm/src/opcode.rs:131-170](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/opcode.rs#L131-L170).

`settle_root(ctx, outcome, output)` binds the result. For transaction pricing,
call [`ctx.settle_with_refund(outcome, gas_limit, calldata_floor)`](src/frames.rs#L375).
The runner authenticates both 32-bit inputs, the original gas limit including
intrinsic gas and the minimum total charge under [EIP-7623](https://eips.ethereum.org/EIPS/eip-7623).
The controller rolls back a failed root before reading the counter, caps
credit at [one fifth of gas spent](https://eips.ethereum.org/EIPS/eip-3529),
then limits the returned gas to `gas_limit - calldata_floor`.
`ctx.settle(outcome)` returns just the unspent execution gas.

[Code deposit](src/opcodes/creation.rs) charges 200 gas per
byte, checks the size and prefix, and journals the sealed digest while the child
is live. Failure faults the creation. See the [exit path tests](tests/opcode.rs#L205).

Seed the authenticated sender, destination, access list and other warm
addresses, including active precompiles, through `ctx.touch_account` before
dispatch. Seed each access-list key with `ctx.touch_slot(owner, index)` too.
For direct precompiles, use the code address to select the handler.
Handlers consume the ordinary hot lanes, read `ctx.calldata()`, and pay
their own gas. Reserve the full result with `ctx.precompile_output(length)`
using a 26-bit byte length, fill its words with `Ram::store` and pass the
range to the runner exit. This buffer incurs no EVM expansion charge.
The parent already paid for its output window.

### Precompile handlers

The [child-call fixture](../../examples/evm_precompiles/program/src/lib.rs)
uses a static child and an unaligned slice of parent RAM. Its entry
uses the same address map as the CALL family. The runner calls
`leave_call` on exit and exposes the full return length, gas, CALL result
and a guarded copy window. The fixture links `precompile::PRECOMPILES`
with the memory, Keccak and integer multiplication workers. A bytecode
runner gets all of these from `evm::EXECUTION`.

| Address | Component or bundle under `evm::precompile` | Gas |
| --- | --- | --- |
| 0x01 | `signature::ecrecover` from `signature::SIGNATURES` | 3000 |
| 0x02 | `digest::sha256` from `digest::DIGESTS` | 60 + 12 per input word |
| 0x03 | `digest::ripemd160` from `digest::DIGESTS` | 600 + 120 per input word |
| 0x04 | `identity` with the calldata copy worker | 15 + 3 per input word |
| 0x05 | `modexp::modexp` from `modexp::MODEXP` | EIP-7883, minimum 500 |
| 0x06 | `bn254::ecadd` | 150 |
| 0x07 | `bn254::ecmul` | 6000 |
| 0x08 | `pairing::bn_pairing` | 45000 + 34000 per pair |
| 0x09 | `blake2::blake2f` from `blake2::BLAKE2` | One per round |
| 0x0a | `pairing::kzg::evaluate` | 50000 |
| 0x0b | `bls::g1add` from `bls::BLS` | 375 |
| 0x0c | `bls::g1msm` from `bls::BLS` | Discounted 12000 per pair |
| 0x0d | `bls::g2add` from `bls::BLS` | 600 |
| 0x0e | `bls::g2msm` from `bls::BLS` | Discounted 22500 per pair |
| 0x0f | `pairing::bls_pairing` | 37700 + 32600 per pair |
| 0x10 | `bls::map::map_fp` from `bls::BLS` | 5500 |
| 0x11 | `bls::map::map_fp2` from `bls::BLS` | 23800 |
| 0x100 | `signature::p256verify` from `signature::SIGNATURES` | 6900 |

[BN254](src/precompile/bn254.rs) and the [signature handlers](src/precompile/signature.rs)
share [curve::CURVES](src/precompile/curve.rs) and the integer multiplication
port. A joint multiplication walks both scalars from the highest set bit
and selects one of ∞, P, Q or P + Q at each step. Reductions prove the
full product identity and the bound on the remainder. ECRECOVER also
uses Keccak for the address. It accepts high s. Transaction and authorization
callers of `signature::signer` apply their own low-s rules.

Invalid BN254 inputs consume the child gas and fault. Invalid signatures
return successfully with empty output. P256VERIFY requires exactly 160 bytes.
BN254 addition, multiplication and ECRECOVER use right-zero padding
and ignore excess bytes.

[MODEXP](src/precompile/modexp.rs) checks each 256-bit length against
1024 before computing any offsets. Osaka charges for the high 32 bytes
of the exponent and adds 16 iterations for each remaining byte. The
[arithmetic](src/precompile/modexp/arithmetic.rs) uses 1, 2, 4, 8, 16 or
32 limbs of 256 bits. A hint selects the smallest supported width for
the base and modulus. The selected path checks the discarded bits.
Recursive products reduce to the same integer multiplication port as
MUL. Every division proves the full product identity and bounds its
remainder. A zero modulus returns exactly the declared number of zero bytes.

Include `input_block` for the fixed-width curve and BLAKE2F arguments.
It reads up to four words from a zero-padded calldata view. Sharing this
step keeps the RAM alignment branches out of the callers' return paths.

[BLS12-381](src/precompile/bls.rs) uses the 512-bit product and remainder
workers from MODEXP. Pure arithmetic uses synchronous calls. Only loops
and memory accesses need the controller clock. The G1 and G2 components
share the scalar traversal and addition formulas. A G2 coordinate packs
two canonical residues, with the real coefficient first in calldata.
Addition checks the curve equation. Each finite MSM point also has to
vanish when multiplied by the subgroup order, even if its scalar is zero.
The [batch parser](src/precompile/batch.rs) verifies the complete input
length and looks up the EIP-2537 rate with a constrained one-hot index.

The [field maps](src/precompile/bls/map.rs) apply simplified SWU, the
isogeny and cofactor clearing. A non-square branch proves that the
first candidate is nonzero and becomes a square when multiplied by
the specified non-residue. The map checks the root sign before the
isogeny. The G2 cofactor calculation uses RFC 9380 section G.3.

The [pairing handlers](src/precompile/pairing.rs) share an optimal Ate
loop and a product check over a degree-12 extension. BN254 accepts an
empty product and reads the imaginary coefficient first. BLS12-381
requires at least one pair and reads the real coefficient first. Both
validate the other point even when one point is infinity. A valid
nonidentity product returns a zero word. Malformed input faults.

[Point evaluation](src/precompile/pairing/kzg.rs) checks the versioned
commitment hash, both scalar bounds and both compressed points. It
uses the BLS product check with the fixed Ethereum setup points G₂
and sG₂. Success returns 4096 and the scalar modulus in two words.

Scalar bits, MSM terms, pairing steps, BLAKE2F rounds and MODEXP limbs use DSL loops
so the WG1 call stack stays bounded as the input grows. Each iteration
still produces its own constrained record.

[SHA-256 and RIPEMD-160](src/precompile/digest.rs) share a 64-byte
traversal. For n bytes, block floor(n / 64) contains the delimiter and
block floor((n + 8) / 64) contains the length. The two compression functions
use different word and length byte orders. RIPEMD-160 returns 12 zero
bytes followed by the digest. [BLAKE2F](src/precompile/blake2.rs) requires
213 bytes and a final flag of zero or one. Its schedule selects the
permutation separately so all ten permutations share the same round.

The [word adder](src/precompile.rs) witnesses the wrapping sum s. The
incoming carry vector is c = x ⊕ y ⊕ s. Checking that c equals the
majority of the three left-shifted inputs x, y and c fixes bit zero
and propagates carries up to the word boundary. This keeps each output
local when several hash rounds reuse the sum.

Run the [boundary and proof tests](../../examples/evm_precompiles/tests/precompiles.rs)
from the repository root.

```sh
cargo xtask codegen evm_precompiles
cargo test --locked --release --manifest-path examples/evm_precompiles/Cargo.toml --features proof
```

## Resource and compiler boundaries

| Interface | Responsibility and reduction |
| --- | --- |
| [`Hot`](src/hot.rs#L101) | `ctx.hot()` exposes transaction 24, step 40, PC 32, image 32, gas 32, height 11, paid words 21, frame birth 40, depth 10, opcode 8 and read-only flag 1. Widths are bits. The [four lanes](src/hot.rs#L9) total 251 bits. |
| [`Frames`](src/frames.rs#L71) | For raw `enter` set the continuation explicitly. Raw word reads check paid extent only. Use the byte views to restrict reads to the communicated slice. |
| [`Stack` and `Ram`](src/memory.rs#L4) | Both reduce to timestamped scratch cells. Raw RAM uses 21-bit word indices. `grow_memory` and `charge` assume success. Use the checked byte helpers and [`try_charge`](src/opcode.rs#L120) for fallible instructions. |
| [`Kv`](src/storage.rs#L175) | `Table::{Storage,Account,Transient}` + `.at(account, index)` select a slot with a 160-bit account and 256-bit key. `get` reads, `set` returns the old word and journals the write. Check static restrictions and opcode-specific gas first. |
| [`Catalog` and `Boundary`](src/boundary.rs#L14) | The program authenticates initial values, publishes preloaded code and opens persistent keys once, then closes them and binds outputs. Current [`Rom`](src/memory.rs#L33) reads published 256-bit words only. |
| [`CodeLoader` and `CodeReader`](src/code.rs#L23) | Load advised bytes against an expected hash or read a paid RAM range. Close every sealed image at the block boundary. See [code loading](#code-loading-and-dispatch). |
| [`Coordinator`](src/backend.rs#L132) and [workers](src/workers.rs#L19) | Ordered advice updates WG1 state. Timestamped [channel tuples](src/channels.rs#L8) constrain resource histories. Passive workers check [return copies](src/workers.rs#L320), rollback and history closure one row at a time. |
| [`Program`](../../src/dsl/build/program.rs#L191) | Select the root, configuration, state, inputs and registry, including `...evm::RESOURCES`. WG1 discovers invocations. WG2 writes witnesses and images. [Lowering guide](../../docs/review/pipeline.md) |

- [`wtns_input` and `wtns_return`](../../src/dsl/build/program.rs#L151) participate in the call receipt. `unconstr_input` and `unconstr_return` are executor-only. Ordered [advice](../../dsl-macros/src/lib.rs#L217) must stay on its selected path.
- A raw [dispatch](src/hot.rs#L285) includes both scheduling advice and a constrained call. Either half alone is insufficient.

## How Hot finds a frame

[`ctx.frame_id()`](src/hot.rs#L260) joins the transaction from hot word 0
with the birth tick from word 3. Its value is `(tx << 40) | born`. This key
identifies both the current [Frame](src/frames.rs#L116) and the [Parent](src/calls.rs#L96)
saved when entering it. The root has birth zero and no suspended parent.

Suppose A enters B at tick 7. A's clock at suspension is B's birth, so the
first saved hot word already holds the lookup key. At tick 19 B still looks
up both records using `(tx, 7)`. On return A recovers its own birth from
the saved fourth word and keeps the advancing clock. A sibling can reuse
B's depth and RAM bank. Its later birth distinguishes the two frames.

WG1 keeps frames and saved parents on stacks. Each frame opens five
histories under the same frame ID. The account, caller and value use
channels 4, 23 and 24 respectively. They start at the same birth tick
and advance independently. Channel 20 holds the input view and channel
21 holds the latest return view. Each view packs the backing frame's birth, paid word count,
byte offset and byte length in 113 bits. The saved parent also carries
the output destination and return policy.

A read consumes the selected history's tuple, checks its previous step
and emits the same payload at the current step. A return replaces only
the output view. Retirement consumes the last tuple of each history at
one final step before WG1 pops the frame.

Channel 22 binds immutable environment words to a 24-bit owner and a
33-bit index. Owner zero means the whole block. Other owners are transaction
ordinals. Scalar indices fit in a byte and vector elements set bit 32.
The access time uses all 64 bits because the same block word can be read
in several transactions.

## Single-use messages

The [`Clock` capability](src/clock.rs) issues a ticket by adding one to the
40-bit step with overflow checked. The transaction occupies the high 24 bits
and stays fixed. The call on channel 1 includes the ticket in its arguments.
There is exactly one channel 2 reply, encoded as
`[2:8, ticket:64, end:40, payload...]`.

| Operation | Authenticated argument suffix | Source of `end` | Native return |
| --- | --- | --- | --- |
| `call_tail_only` | Ticket | Low 40 bits of the ticket | Payload |
| `call_clocked` | Ticket, live step | Final step of the borrowed clock | Payload, final step |

[`TailOnly`](OPCODES.md#calling-a-returning-helper) forwards only the ticket.
It projects the step at the exit without extra witnesses. `Clocked` can issue
nested calls. Its caller suspends and adopts the final step upon return.
The exit passes its native results directly to the caller in both cases.
`forward` transfers the existing obligation to a helper of the same kind.
Only the final helper replies. Each target ID has one fixed input layout.

For example, `ctx.call_clocked(id!(work), &[], [64])` can invoke this helper.

```rust
use evm::{Clock, Clocked};
use rcs::dsl::build::{Builder, component};

#[component(wtns_inputs = [64, 40])]
fn work(b: &mut Builder) {
    let mut c = Clocked::receive(b);
    let stamp = c.fresh_tick();
    c.reply([stamp]);
}
```

The [nested fixture](../../tests/wg1/loops.rs) runs a ticket-only loop
inside a clocked loop. The [proof tests](../../tests/wg1/check_loops.rs)
reject swapped answers at either level and a forged clock rewind.

### Clock invariant

Reserve channel 2 exclusively for these replies. Authenticate a single clock
per transaction. Each helper must start from a matching authenticated call,
forward its frozen ticket to exactly one successor on each path and reply
exactly once. Only `call_clocked` can lend the clock. Never fabricate a
ticket or clock from advice, fork a cursor or add public channel 2 tuples.

Under these conditions, `end >= ticket.step` follows globally. Suppose a
reply violates this and choose one with largest offending ticket step `k`.
A `call_tail_only` reply always returns `k`. A clocked helper starts at `k`.
Its first decrease below `k` must be a nested return. Issuing that call
allocated a strictly larger step `j`. Channel 2 balance requires a reply
for `j` ending below `k`, contradicting maximality. This argument works
even before establishing ticket uniqueness.

Now consider the earliest duplicated step. Each enclosing call opened at
a smaller, unique step, so its reply accounts for its entire interval.
Successive allocations advance strictly and child intervals stay inside
their parent's interval. This rules out the duplicate.

## Write-once ROM

[`WriteOnceRom`](src/memory.rs) is an interface for a table of immutable cells.
The executor can initialize a key during execution, then read it repeatedly.
The circuit must enforce a single write per key and prove it precedes every
read, including across component calls. Each table has its own key space.
There is no default value for an absent key.

## Code loading and dispatch

Close code histories **once at block end** after all publications and
accesses, including those in reverted frames. The registry determines
which histories are open.

- For `TransactionRunner`, register `evm::transaction::ENGINE` and call
  `evm::transaction::engine::close_images(b)`. This settles outstanding
  instruction records and then closes the raw images. See
  [component-libraries/evm/src/transaction/engine.rs:9-22](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/transaction/engine.rs#L9-L22) and the example in
  [examples/evm_execution/program/src/lib.rs:65-78](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/examples/evm_execution/program/src/lib.rs#L65-L78).
- A standalone program using only the raw code store calls
  `evm::code::close_images(b)`. Its registry needs `evm::code::IMAGES`,
  `evm::keccak::HASHING` and the custom Keccak port. Both `EXECUTION` and
  `ENGINE` already include these. See
  [component-libraries/evm/src/lib.rs:58-64](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/lib.rs#L58-L64) and
  [component-libraries/evm/src/code/history.rs:279-289](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/code/history.rs#L279-L289).

### Publishing code images

- Supply each code preimage once via `Coordinator::supply_code(hash, bytes)`.
  The hash is in EVM stack order. The coordinator also retains code produced by
  CREATE, CREATE2 and authorization processing within the block. Call
  `ctx.load_advised_code(expected)` with the authenticated account hash.
  The [resolver](src/code.rs) can reuse a sealed image by reading its
  timestamped header, checking its digest and returning its recorded length.
  On a miss, each chunk feeds the scanner, ROM and [sponge](src/keccak.rs)
  on the same wires. The caller owns authentication of the expected hash.
  **Workload-dependent, review separately.** Budget a full load and a
  resolver call for every lookup when estimating worst-case costs.
- For an already paid range, `ctx.load_memory_code(range)` publishes the
  exact bytes. Both entry points return `SealedImage { id, byte_len, digest }`
  with the digest in EVM stack order. `CodeLoader` also accepts explicit
  words through `new_image`, `append_word` and `seal_image`.
- Each 32-bit ID has a seal at slot zero, containing the digest and length.
  Slots 1 through ceil(length / 32) contain the words and their JUMPDEST masks.
  The last word has a constrained zero suffix. A raw read consumes the
  previous tuple and reissues its payload at a strictly later time.
- The closing walk consumes each slot of every image exactly once, counting
  down from the last ID to 1. The sealed length fixes the number of words.
  Images survive a revert. Only the account reference rolls back.

Use `ctx.code_view(image)` for CODECOPY. The separate time-zero catalogue
still supports `ctx.rom_view(image, len)` for externally bounded raw words.

### Transaction instruction ROM

The block and single-transaction programs both use the original byte PC.
The host records instruction starts when it seals an image. It assembles
PUSH values on demand. The proof authenticates first reads against the
sealed code and carries each instruction forward with a strictly
increasing timestamp. A repeated read binds the image ID, PC and opcode.
For PUSH1 through PUSH32 it also binds the full 256-bit stack value.
PUSH0 uses the short record. A truncated immediate has a zero suffix.

A taken jump checks all 256 destination bits. The first JUMPDEST read
uses the sealed jump mask. A repeat consumes the short record for opcode
0x5b at that image and PC. Both paths run JUMPDEST directly and charge
its gas once. The failure path checks the destination against the raw
code. An untaken JUMPI continues at the next byte.

| Operation | Implementation |
| --- | --- |
| Host index and immediate reads | [component-libraries/evm/src/code/history/decoded.rs:14-80](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/code/history/decoded.rs#L14-L80) |
| Short instructions, PUSH and implicit STOP | [component-libraries/evm/src/code/instruction.rs:145-197](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/code/instruction.rs#L145-L197) |
| Taken jump | [component-libraries/evm/src/code/instruction.rs:199-226](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/code/instruction.rs#L199-L226) |
| Jump conditions and gas | [component-libraries/evm/src/opcodes/mod.rs:166-196](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/opcodes/mod.rs#L166-L196) |
| PUSH gas, stack and PC | [component-libraries/evm/src/opcodes/mod.rs:283-300](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/opcodes/mod.rs#L283-L300) |
| Block settlement | [component-libraries/evm/src/block/runner.rs:548-569](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/block/runner.rs#L548-L569) |
| Single-transaction settlement | [examples/evm_execution/program/src/lib.rs:27-33](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/examples/evm_execution/program/src/lib.rs#L27-L33) |

### Standalone bytecode runner

The default fetch reads the sealed byte, sets the instruction and
dispatches it once. The supplied PC is a byte offset. Out-of-range
fetches produce STOP.

```rust
use evm::{CodeReader, Context};
use rcs::dsl::build::{AffineUN, CallConvention};

fn next_at<'a, 'cfg, C: CallConvention>(mut ctx: Context<'a, 'cfg, C>, pc: AffineUN)
where
    Context<'a, 'cfg, C>: CodeReader,
{
    let image = ctx.hot().code_id();
    let opcode = ctx.code_byte(image, pc);
    ctx.set_instruction(pc, opcode);
    ctx.dispatch_opcode();
}
```

Run the [direct WG1 and WG2 fixtures](../../examples/evm_code/tests/code.rs)
from the repository root. The proof feature exercises the full verifier on
an advised image. RAM fixtures seed their frame and scratch history directly.

```sh
cargo xtask codegen evm_code
cargo test --locked --release --manifest-path examples/evm_code/Cargo.toml --features proof
```

## Shared handlers

The DSL invokes `CallConvention::accept` once before building each component
with witness arguments. A single dispatch ID becomes a constant. For a body
registered under several IDs, the EVM convention extracts the opcode from
the four hot words and constrains it to the registered set. The body can read
the accepted ID with `b.component_id()`. Its receipt binds that ID and the
full context. The passive resource workers keep their own history checks.

The example registers one continuation for 8–11, 63 and 250–255. These
synthetic IDs exercise gaps in the set. Dispatching 63 reaches that one
body and produces a receipt for 63. The symbolic `id!(resume)` selects
the primary ID 8. `witness::component_index(id)` gives the dispatch
entry. `built.paths(entry)` lists its physical layouts in DFS order.
Use `record.component` for the selected WG2 layout. The
[`EXECUTION` bundle](OPCODES.md#osaka-registry-checks) reserves all 256
byte values before assigning internal IDs. Use `id!` in the DSL and
`witness::id!` after code generation. A custom port's tuple carries
its dense component index even if dispatch IDs differ.

## Execution and packing

WG1 applies each state change synchronously. It can schedule passive rows for
return copies, undo, journal release and history closure in any order. They
carry immutable inputs and never mutate the coordinator. WG2 can replay those records in
parallel. Timestamps and ordered cursors constrain the logical order.

The hot transfer is 251 bits in four WG1 words. Fields below run low to high.

| Word | Fields and bit widths |
| --- | --- |
| 0 | local tick 40, transaction 24 |
| 1 | PC 32, code image 32 |
| 2 | gas 32, stack height 11, paid memory words 21 |
| 3 | frame start tick 40, depth 10, opcode 8, read-only 1 |

A transaction starts at tick zero. Each history advances strictly on every
read or write, including undo. Independent histories can share one timestamp.
A getter can read an environment word and write a new stack slot at its
incoming dispatch tick. Checked increments prevent a carry into the transaction
prefix. Multiple accesses can belong to one instruction. Gas is below 2³².
Memory growth charges the difference in C(w) = 3w + floor(w² / 512), computed
in 34 bits. At maximum gas, memory alone can pay for 1,482,142 words.

The coordinator stores stack and RAM in separate dense arrays per depth.
Push consumes the previous cell even at a reused depth. RAM reads and partial
writes treat a cell last seen before frame entry as zero. Growth itself does
no per-word work. Accessing a high index grows the backing array, and settlement
scans the allocated range, emitting one row per touched cell.

POP checks and decreases the height without accessing scratch. A later
push consumes the inactive slot's old history, or settlement closes it.
DUP and SWAP use the underflow check to locate the other operand. Both
slots share the dispatch tick because their addresses are distinct. A
SWAP consumes each old word and publishes the other word at that address.

For an instruction with a synchronous stack result, read the operands at
the incoming dispatch tick. Each checked decrement selects a different
address. Keep the deepest slot open through the computation, including any
worker calls. On success, publish the result at that address and restore
one unit of height. On a late fault, close the read with its old value
and keep the reduced height. A callback must leave the stack untouched.
PUSH1 through PUSH32 can also use the current tick because the code and
instruction histories are independent of the destination slot.

Input-only instructions can use the same checked decrements, including
the optional value in CALL and CALLCODE, the salt in CREATE2 and each LOG
topic. The frame owner's history is independent of every operand. SLOAD,
SSTORE, TLOAD and TSTORE can therefore read the owner at dispatch too.
If a call returns zero without entering a child, its result goes into a
slot already read at dispatch and needs a later timestamp.

Storage, account fields and transaction-local transient storage share a sparse
map and a single undo log. Use `Table::Storage.at(account, index)` or the
corresponding `Account` or `Transient` handle. Child success leaves writes
available for an ancestor to undo. Revert and fault restore old values in
reverse order at new timestamps. Fault also burns the remaining frame gas.
Code bytes stay immutable. Reverting deployment rolls back the account's
stored code hash. [Creation tracking](../../docs/review/evm-state.md#creation-and-storage-reset) spans transactions within a block.

The [slot domain](src/storage.rs#L19) packs the transaction ordinal in the low
24 bits and a kind in the high 3 bits. Ordinal zero selects block tables.
For nonzero ordinals, kinds 0 through 7 select transient storage, account
warmth, the written flag, original storage, slot warmth and the refund
counter, followed by logs and the deletion flag. The refund counter uses
address and index zero. The deletion flag uses the owner and index zero. Settlement
closes each local history in order of the 420-bit cursor. From high to low
it contains a leading one, kind, address and full slot index.

Include all of [`RESOURCES`](src/workers.rs). Settlement consumes each
surviving undo record once. The release tuple carries the transaction,
decreasing journal head and settlement tick. Ordinary records preserve the
tick. Each fresh storage or deletion record advances it once. The two
specialized workers apply [deferred deletion](../../docs/review/evm-state.md#creation-and-storage-reset)
before the controller closes local histories.

Worker records derive `Lanes`. Their field order determines both the component
input widths and the number of u64 words reserved by the coordinator.
`bind_private_inputs` adds those fields to the witness. The worker must
authenticate them through the corresponding channel and range checks.
For example, the [fresh storage worker](https://github.com/morgana-gpt/zoltraak/blob/c8fb27048e552d1fc3f775ad6a85d9fa5489eb66/component-libraries/evm/src/workers.rs#L109-L146)
reads the deletion flag first and binds the stored value only on deletion.

## Running the two-transaction example

From the repository root on the native RS64 build used for proving, run

```sh
cargo xtask codegen evm
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml
cargo test --locked --release --manifest-path examples/evm/Cargo.toml --features proof
```

The [example](../../examples/evm/program/src/lib.rs) exercises nested creation,
rollback, sibling depth reuse and faults. It also checks unaligned return
copies, truncated output and a zero-capacity destination. The [tests](../../examples/evm/tests/context.rs)
change saved destinations, policies, copy records and code keys after WG1.
They compare serial and parallel witness images and verify both ordinary and
maximum-gas inputs. The recreation entry also verifies deletion followed
by redeployment at the same address and a reverting parent that cancels
deletion. Omit `--features proof` to run the witness checks alone.
