# EVM opcode coverage and shared helpers

Use the [opcode API](README.md) for code you write today. This checklist maps
[opcode families](https://ethereum.org/developers/docs/evm/opcodes/) to the
remaining shared work. **Names in the proposed interfaces below are sketches.**
If an assignment needs one, report the missing contract to its owner. Keep
temporary runner hooks, raw memory loops and private state layouts out of opcode bodies.

The working target is [Osaka](https://eips.ethereum.org/EIPS/eip-7607),
including [Prague](https://eips.ethereum.org/EIPS/eip-7600). Relative to Cancun,
add CLZ to the arithmetic assignment and delegation to call entry. The existing
memory, frame return and storage helper contracts still apply.

## What can start now

“Ready” means an author can construct and [preview](OPCODES.md#first-opcode)
the body. The [fixture](tests/common/mod.rs#L51) supplies synthetic fetch,
exit and byte bounds. Executing branching bodies still needs DAG lowering.

Assign the ready rows and the shared arithmetic work independently. For the
next group, expose code reads and jump validation first. That unblocks 32
PUSH instructions, CODESIZE, JUMP and JUMPI without waiting for bulk copies.

| Status | Instructions | Dependency or review point |
| --- | --- | --- |
| Ready | ADD, SUB, SIGNEXTEND, LT, GT, SLT, SGT, EQ, ISZERO, AND, OR, XOR, NOT, BYTE, SHL, SHR, SAR, CLZ | See the [word circuits](src/opcodes/word.rs). |
| Ready | POP, DUP1–DUP16, SWAP1–SWAP16, PUSH0, PC, MSIZE, GAS, JUMPDEST | Prove room for net stack growth. MSIZE returns bytes. GAS observes the balance after charging. |
| Ready | MLOAD, MSTORE, MSTORE8, CALLDATALOAD, CALLDATASIZE, RETURNDATASIZE | Use [checked byte helpers](OPCODES.md#byte-memory). Root calldata needs a real runner binding. |
| Ready | ADDRESS, CALLER, CALLVALUE, TLOAD, TSTORE | Use the executing account. Branch to fault for [static TSTORE](https://eips.ethereum.org/EIPS/eip-1153). |
| Ready | STOP, RETURN, REVERT, INVALID | Use the [exit helpers](OPCODES.md#returning-a-slice). The registry also needs a fault handler for unassigned bytes. |
| Ready | MUL, DIV, SDIV, MOD, SMOD, ADDMOD, MULMOD, EXP | Register [Mul256 and the recursive EXP helper](OPCODES.md#osaka-registry-checks). See [wide arithmetic](#word-arithmetic). |
| Needs controller | CALLDATACOPY, RETURNDATACOPY, MCOPY | [Range copying](#copying-bytes) with distinct source rules. |
| Needs runner | PUSH1–PUSH32, CODESIZE, CODECOPY, JUMP, JUMPI | [Code access](#code-and-environment) through the generic opcode interface. CODECOPY also needs range copying. |
| Needs runner | ORIGIN, GASPRICE, BLOCKHASH, COINBASE, TIMESTAMP, NUMBER, PREVRANDAO, GASLIMIT, CHAINID, BASEFEE, BLOBHASH, BLOBBASEFEE | [Authenticated transaction and block inputs](#code-and-environment). |
| Needs state | SLOAD, SSTORE, BALANCE, SELFBALANCE, EXTCODESIZE, EXTCODEHASH, EXTCODECOPY | [Account and storage contracts](#accounts-and-storage). EXTCODECOPY also needs range copying. |
| Needs state and controller | CALL, CALLCODE, DELEGATECALL, STATICCALL, CREATE, CREATE2, SELFDESTRUCT | [Entry effects and rollback](#calls-and-creation). The return protocol already exists. |
| Needs controller | KECCAK256, LOG0–LOG4 | [Consume an exact paid range](#hashing-and-logs). Logs also need a transaction output. |

## Guards and gas

**Controller, proposed.** These are conveniences over available constraints.
They let authors consistently branch to `Outcome::Fault` for reachable errors.

- `ctx.stack_overflow(extra: u16) -> bool` checks net growth. For DUP16
  require 16 existing entries and room for one more. Today a full stack can
  be detected with `!ctx.stack_underflow(1024)`. [`push`](src/memory.rs#L148)
  alone makes overflow unsatisfiable. The [fault path](https://ethereum.github.io/yellowpaper/paper.pdf#page=15)
  must remain representable.
- `ctx.is_static() -> bool` branches on `ctx.hot().read_only()`. Check the
  [instruction-specific rules](https://eips.ethereum.org/EIPS/eip-214).
  Apply the check before any storage write, even when the value stays unchanged.
- `ctx.try_charge_words(len, rate) -> bool` charges the instruction's per-word
  cost. Check `ceil(len / 32) * rate` before narrowing to the 32-bit gas register.
  [`try_charge`](src/opcode.rs#L75) accepts a 32-bit fee. A huge length must
  produce a fault even when its low bits are zero.

## Copying bytes

**Available in previews.** Use [fixed-size loads and stores](OPCODES.md#byte-memory)
for 1–255 words. [Byte views](OPCODES.md#calldata-and-returndata) support
`load_words_padded::<N>` and `read_bytes` for fixed-size chunks.

**Controller, proposed.** Offsets and lengths below are 256-bit stack wires.
Memory helpers charge expansion. The opcode pays base and copy gas once.
Failure returns `false` or `None` and the opcode immediately faults.

| Proposed operation | Contract |
| --- | --- |
| `ctx.try_store_prefix(dst, word, n) -> bool` | Store the first 0–32 bytes, most significant byte first. Expand only through the written range. |
| `ctx.calldata().try_copy_to_memory(dst, src, len) -> bool` | Copy exactly len bytes. Zero-fill missing input and never wrap a huge source offset back to zero. |
| `ctx.returndata().try_copy_to_memory(dst, src, len) -> bool` | Check the whole source with [`try_slice`](src/bytes.rs#L189) before writes. Even an empty copy past the end [faults](https://eips.ethereum.org/EIPS/eip-211). |
| `ctx.try_codecopy(image, dst, src, len) -> bool` | Copy from an authenticated image with zero extension. CODECOPY uses the current image. EXTCODECOPY resolves the account first. |
| `ctx.try_mcopy(dst, src, len) -> bool` | Expand through both ranges for nonzero length. Preserve the original source for either [overlap direction](https://eips.ethereum.org/EIPS/eip-5656). |

The [existing worker](src/workers.rs#L128) copies a child return prefix to
its parent. It reads at depth `d + 1`, writes at depth `d` and advances forward.
Generalize its partial-word updates. Keep the selected source, copy direction
and exact length constrained. A live [byte view](src/bytes.rs#L144) already
borrows the cursor, so a view copy should consume the view without a second
mutable borrow of `ctx`.

Test lengths 0, 1, 31, 32 and 33, mismatched alignments, both overlap
directions, identical starts, untouched guard bytes and offsets near 2²⁵⁶.
A one-byte destination at offset 31 must fit in one paid word.

## Code and environment

**Runner, proposed.** The [opcode macro](../../dsl-macros/src/lib.rs#L192)
only requires [`OpcodeRunner`](src/opcode.rs#L11). Importing
[`CodeReader`](src/code.rs#L38) alone cannot give a generic body code access.
Expose the following through `Context` backed by runner hooks. Extend the
preview fixture at the same time.

- `ctx.code_size()` returns the logical byte length as a stack word.
  `ctx.push_immediate(n)` reads 1–32 bytes starting at PC + 1, right-pads
  missing bytes with zero, and returns a stack word. Advance by 1 + n.
- `ctx.try_jumpdest(dst) -> Option<Wire>` checks the full destination, then
  returns the verified 32-bit PC. Reject a JUMPDEST byte inside PUSH data.
  Skip the check entirely on an untaken JUMPI. [`next_at`](src/opcode.rs#L91)
  expects an already validated PC.
- `ctx.tx_field(field)`, `ctx.block_field(field)`, `ctx.block_hash(number)`
  and `ctx.blob_hash(index)` return authenticated stack words. Use closed
  field enums. Constrain out-of-range lookups, including a high nonzero limb.
  The transaction ordinal in `Hot` only identifies the transaction.
- Bind root input length and words to the same external data. The current
  [default](src/opcode.rs#L23) gives the root empty calldata. Preserve the
  existing parent and child views for nested calls.

## Accounts and storage

**State and controller, proposed.** Use one account layout for every opcode.
[`Kv`](src/storage.rs#L43) provides current values and journaled writes.
It does not assign meanings to account slots or calculate access costs.

- `ctx.account(address)` exposes existence, balance, nonce, stored code hash
  and image. Distinguish [absent or empty accounts](https://eips.ethereum.org/EIPS/eip-1052)
  from a nonempty account with no code. EXTCODE* reads the stored code.
- `ctx.resolve_call_code(address)` returns the execution target and additional
  access cost. Follow [EIP-7702](https://eips.ethereum.org/EIPS/eip-7702) once.
  For CALL to A delegating to B, keep A as the account and use B's image for
  CODESIZE, CODECOPY and fetch. EXTCODESIZE(A) still sees the 23-byte indicator.
  Warm B and include its access cost before capping forwarded gas. Test a
  second delegation and a delegation to a precompile, which yields empty code.
  The runner also resolves delegated transaction destinations.
- `ctx.touch_account(address)` and `ctx.touch_slot(key)` return the previous
  warm bit and record the access. Initialize the transaction's warm sets,
  restore them on rollback and keep them independent of storage writes.
  See [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929).
- `ctx.original_storage(key)` reads the transaction-start value. The
  [catalogue opening](src/boundary.rs#L54) covers a whole block. If tx 1
  commits 7 → 9, tx 2 must see original 9 even after it writes 11.
- `ctx.adjust_refund(delta)` journals a signed change. SSTORE needs original,
  current and new values plus the sentry gas check. Apply the cap at settlement.
  Keep refunds separate from spendable gas. See [EIP-2200](https://eips.ethereum.org/EIPS/eip-2200)
  and [EIP-3529](https://eips.ethereum.org/EIPS/eip-3529).
- `ctx.selfdestruct(beneficiary)` needs the creation-in-this-transaction
  marker, balance handling and a reversible deletion record. Apply the
  [EIP-6780 deletion rule](https://eips.ethereum.org/EIPS/eip-6780).

## Calls and creation

**Controller and state.** The [continuation](src/calls.rs#L144) saves the PC,
switches frames and handles the return. The following entry operations still
need shared contracts. Keep the existing return path.

1. **Proposed `quote_call`.** Handle the full requested gas, costs, memory,
   [forwarding cap](https://eips.ethereum.org/EIPS/eip-150) and stipend.
   Return the caller debit and child gas separately. [Suspension](src/frames.rs#L170)
   currently uses one amount for both. Define who charges each part and test
   no-child cases against the [gas rules](https://raw.githubusercontent.com/ethereum/execution-specs/master/src/ethereum/forks/osaka/vm/gas.py).
2. **Proposed `invoke_call` and `invoke_create`.** Accept a checked call kind,
   accounts, gas quote and paid ranges or init image. Place value transfer
   after the [child checkpoint](src/frames.rs#L171) and before its first
   instruction. `FrameInfo.value` describes CALLVALUE. It moves no funds.
   A transfer written before `ctx.call` survives the [child rewind](src/storage.rs#L90).
   On a reverting CALL, restore both balances and keep the caller's earlier
   writes. See [message execution](https://raw.githubusercontent.com/ethereum/execution-specs/master/src/ethereum/forks/osaka/vm/interpreter.py).
3. Prove call-depth and balance failures, static restrictions, empty-code
   success and precompile routing. [`call_without_child`](src/calls.rs#L62)
   clears returndata and pushes a flag. It assumes the path and its effects
   have already been justified. A precompile can produce bytes.
4. For creation, authenticate init code, address derivation, nonce ordering
   and collision checks. The creator nonce can survive a failed child while
   the endowment rolls back. Test both independently. The runner owns code
   deposit. See [creation and call paths](https://raw.githubusercontent.com/ethereum/execution-specs/master/src/ethereum/forks/osaka/vm/instructions/system.py).

Route direct precompiles by full address. Include [BLS12-381](https://eips.ethereum.org/EIPS/eip-2537)
and [P256VERIFY](https://eips.ethereum.org/EIPS/eip-7951) at `0x100`, which
would alias zero if truncated to one byte. Update MODEXP's
[input bounds](https://eips.ethereum.org/EIPS/eip-7823) and [pricing](https://eips.ethereum.org/EIPS/eip-7883).
These are precompile implementations behind the same call interface.

Enforce the [2²⁴ transaction gas cap](https://eips.ethereum.org/EIPS/eip-7825)
at transaction validation. Starting at that cap, a [warm call](https://eips.ethereum.org/EIPS/eip-2929)
with no other costs leaves `g = gas - 100` before forwarding. Repeatedly
forwarding the [maximum](https://eips.ethereum.org/EIPS/eip-150)
`g - floor(g / 64)` allows 501 nested calls. The native
[frame limit](src/hints.rs#L194) alone cannot model a failed call.

## Hashing and logs

**Controller and runner, proposed.** Both operations consume a paid
`MemoryRange` in its owning frame. Charge expansion only once.

- `ctx.keccak256(range) -> Wire` absorbs the exact bytes, pads and returns
  the 256-bit digest. The [existing primitive](../../src/dsl/build/custom.rs#L80)
  permutes 1600 bits. Test empty input and both sides of a rate boundary.
- `ctx.emit_log(range, topics)` binds emitter, ordered topics and bytes to
  transaction output. Discard reverted logs, including successful nested
  logs under a reverting ancestor. Check [static restrictions](https://eips.ethereum.org/EIPS/eip-214)
  before emission.

## Word arithmetic

The [Mul256 port](../../src/dsl/build/custom.rs) binds four 256-bit words
in one BitZ constraint, a × b = c + 2²⁵⁶ × d. Both halves are bound even
when an instruction only consumes the low word.

- The [division helpers](src/opcodes/division.rs) take the quotient as advice,
  bind both halves of quotient × divisor, and prove
  0 ≤ dividend − product < divisor. [Boundary tests](../../examples/evm_words/tests/division.rs)
  supply malformed products. [Proof tests](../../examples/evm_words/tests/bitz.rs)
  use the generated witnesses and the actual multiplication port.
- Share `div_rem` across the signed and unsigned cases. Use unsigned
  magnitudes for SDIV and SMOD. Restore the quotient sign from both inputs
  and the remainder sign from the dividend. The signed minimum divided
  by −1 retains the same bit pattern.
- ADDMOD and MULMOD handle moduli 0 and 1 together. For every larger modulus
  the quotient of ADDMOD's 257-bit sum fits one word. For a 512-bit MULMOD
  product, reduce the high word first if it reaches the modulus. Otherwise
  a single quotient fits, saving one BitZ invocation.
- Share `leading_zeros_and_exp_cost` between [CLZ](https://eips.ethereum.org/EIPS/eip-7939)
  and EXP. The count needs 9 bits because zero gives 256. CLZ (`0x1e`)
  costs [5 gas](https://raw.githubusercontent.com/ethereum/execution-specs/master/src/ethereum/forks/osaka/vm/gas.py)
  and pushes the zero-extended count. EXP uses `32 - floor(clz256(x) / 8)`
  significant exponent bytes. Exponent zero gives one, including for 0⁰.
  For a nonzero exponent the [power helper](src/opcodes/arithmetic.rs)
  currently recurses through `call_sync` with a decreasing count of squarings.
  See the [EXP loop handoff](OPCODES.md#exp-loop-handoff) for the migration.
  The leaf returns the base. Each parent squares the result and multiplies
  by the base once more when the exponent is odd.
