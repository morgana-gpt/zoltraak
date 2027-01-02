# EVM opcode coverage and shared helpers

The [Osaka registry](src/opcodes/mod.rs) covers all instruction bytes.
The [block runner](src/block/runner.rs) links the opcode handlers to the
18 precompiles, signed transactions, system calls and root settlement.
See the [opcode API](README.md) for the interfaces used in handlers.

## Opcode coverage

The [preview fixture](tests/common/mod.rs) supplies synthetic fetch, exit
and byte bounds. The [account example](OPCODES.md#running-account-opcodes)
executes sealed code through both witness passes. The [block example](../../docs/review/evm-block.md)
binds the execution to parent and child headers.

| Instructions | Review point |
| --- | --- |
| ADD, SUB, SIGNEXTEND, LT, GT, SLT, SGT, EQ, ISZERO, AND, OR, XOR, NOT, BYTE, SHL, SHR, SAR, CLZ | See the [word circuits](src/opcodes/word.rs). |
| POP, DUP1–DUP16, SWAP1–SWAP16, PUSH0, PC, MSIZE, GAS, JUMPDEST | Prove room for net stack growth. MSIZE returns bytes. GAS observes the balance after charging. |
| MLOAD, MSTORE, MSTORE8, CALLDATALOAD, CALLDATASIZE, RETURNDATASIZE | Use [checked byte helpers](OPCODES.md#byte-memory). |
| ADDRESS, CALLER, CALLVALUE, TLOAD, TSTORE | Use the executing account. Branch to fault for [static TSTORE](https://eips.ethereum.org/EIPS/eip-1153). |
| STOP, RETURN, REVERT, INVALID | Use the [exit helpers](OPCODES.md#returning-a-slice). Unassigned bytes share the fault handler. |
| MUL, DIV, SDIV, MOD, SMOD, ADDMOD, MULMOD, EXP | Register [Mul256 and the EXP loop](OPCODES.md#osaka-registry-checks). See [wide arithmetic](#word-arithmetic). |
| CALLDATACOPY, RETURNDATACOPY, MCOPY | [Range copying](OPCODES.md#copying-a-runtime-byte-range) with distinct source rules. Bind root calldata through the runner. |
| PUSH1–PUSH32, CODESIZE, CODECOPY, JUMP, JUMPI | [Code access](#code-and-environment) through the generic opcode interface. CODECOPY can copy from an authenticated ROM view. |
| ORIGIN, GASPRICE, BLOCKHASH, COINBASE, TIMESTAMP, NUMBER, PREVRANDAO, GASLIMIT, CHAINID, BASEFEE, BLOBHASH, BLOBBASEFEE | [Publish authenticated transaction and block inputs](#code-and-environment). |
| BALANCE, SELFBALANCE, EXTCODESIZE, EXTCODEHASH, EXTCODECOPY | [Account queries](src/opcodes/external.rs) read the stored code directly. EXTCODECOPY uses the image copy worker. |
| [SLOAD and SSTORE](src/opcodes/mod.rs#L426) | [Storage access order](OPCODES.md#registers-and-storage). The controller journals slot warmth and gas refunds. |
| CALL, CALLCODE, DELEGATECALL, STATICCALL, CREATE, CREATE2 | [Entry, routing and deposit](OPCODES.md#call-continuations). |
| SELFDESTRUCT | [Creation tracking and rollback](#accounts-and-storage). |
| KECCAK256 | [Hash a paid range](#hashing-and-logs). |
| LOG0–LOG4 | [Capture a paid memory range](#hashing-and-logs) and expose committed events to the receipt writer. |

## Guards and gas

Stack underflow, overflow and static violations must all have reachable
fault paths. For DUP16 check for 16 existing entries and room for one more.
The [opcode handlers](src/opcodes/mod.rs) test the high bit of the bounded
stack height before growing the stack. Check `ctx.hot().read_only()`
before a storage write, even when the value stays unchanged.

[`ctx.try_charge_words(len, rate)`](src/opcode.rs#L175)
charges `ceil(len / 32) * rate` with a constant `u32` rate. Unaffordable
lengths return `false` and preserve the gas register.

## Copying bytes

Use [fixed-size loads and stores](OPCODES.md#byte-memory) for 1–255 words.
For a runtime length use the [copy API](OPCODES.md#copying-a-runtime-byte-range).
It covers MCOPY, calldata, returndata and authenticated ROM views. A view
copy consumes the view and borrows the cursor only once. The runner
owns authentication of the transaction input and code images.

The [return worker](src/workers.rs#L269) separately handles copying the child
return prefix to its parent.

Test lengths 0, 1, 31, 32 and 33, mismatched alignments, both overlap
directions, identical starts, untouched guard bytes and offsets near 2²⁵⁶.
A one-byte destination at offset 31 must fit in one paid word.

## Code and environment

[Sealed images](CONTROLLER.md#code-loading-and-dispatch) implement
[`CodeReader`](src/code.rs) on the ordinary context. The default runner
fetches at the supplied PC, updates the instruction and dispatches once.

- `ctx.code_view(image)` obtains its logical length from the seal.
  Use `try_copy_to_memory` on the view for CODECOPY.
- `ctx.code_size()` returns the logical byte length as a stack word.
  `ctx.push_immediate(n)` reads 1–32 bytes starting at PC + 1, right-pads
  missing bytes with zero, and returns a stack word. Advance by 1 + n.
- `ctx.try_jumpdest(dst) -> Option<Wire>` checks the full destination, then
  returns the verified 32-bit PC. Reject a JUMPDEST byte inside PUSH data.
  Skip the check entirely on an untaken JUMPI. [`next_at`](src/opcode.rs#L139)
  expects an already validated PC.

**Runner inputs.**

- Open [BlockEnvironment and TxEnvironment](src/environment.rs) from
  authenticated header and transaction data. Coinbase and origin use
  `Bits<160>`. Scalar values and hashes use `Bits<256>`. Each environment
  has a matching close operation. Use ordinal zero for the shared block
  and the nonzero transaction ordinal for origin, effective gas price and
  blob hashes.
  The runner binds the supplied values to the external statement.
- `ctx.tx_field(field)`, `ctx.block_field(field)`, `ctx.block_hash(number)`
  and `ctx.blob_hash(index)` return `Bits<256>`. Pass `word.untyped()` to
  `ctx.push` at the stack boundary. The scalar handler reads the
  key selected by the accepted opcode. BLOCKHASH uses parent-first offsets
  0 through 255. Supply consecutive headers from the oldest
  requested ancestor through the parent. The [history walk](src/block/body.rs)
  checks every link. A query outside the window returns zero. BLOBHASH uses
  the complete authenticated list and its length. Both compare all 256
  operand bits before indexing.
- The [transaction engine](src/transaction/engine.rs) binds root calldata
  to the signed envelope. The [block runner](src/block/runner.rs) supplies
  system inputs. Nested calls use the saved parent view.

## Accounts and storage

The [state walker](../../docs/review/evm-state.md) binds account indices
0–3 to presence, nonce, balance and stored code hash. [`Kv`](src/storage.rs)
provides current values and journaled writes.

- `ctx.account(address)` returns the [four fields](src/account.rs). Load a
  sealed image against the stored digest only when code is present.
- BALANCE and SELFBALANCE read only the balance field. [EXTCODEHASH](https://eips.ethereum.org/EIPS/eip-1052)
  returns zero for absent and empty accounts. A live account without code
  returns the Keccak digest of the empty byte string.
- `ctx.resolve_call_code(account)` selects bytecode, a precompile or empty
  code after the initial access charge. It follows [EIP-7702](https://eips.ethereum.org/EIPS/eip-7702)
  once and charges the delegated access before the gas cap. For CALL to A
  delegating to B, A remains the account. CODESIZE, CODECOPY and fetch use
  B's image. EXTCODESIZE(A) still sees the 23-byte indicator.
- `ctx.touch_account(address)` returns the previous warm bit and journals
  the touch. Seed the authenticated transaction addresses including active
  precompiles before dispatch. See [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929).
- `ctx.original_storage(owner, index)` returns the transaction-start word.
  If tx 1 commits 7 → 9, tx 2 sees original 9 even after it writes 11.
  [Creation](../../docs/review/evm-state.md#creation-and-storage-reset)
  makes this value zero until the next transaction or a revert.
- [`ctx.touch_slot(owner, index)`](src/storage.rs#L276) returns the previous
  warm bit. Seeding an access list and reading in a static frame use this same
  helper. Warming an account leaves all of its slots untouched.
- [`ctx.storage_values(owner, index)`](src/storage.rs#L245) returns the
  original and current words together for [SSTORE pricing](src/opcodes/gas.rs#L52).
- [`ctx.adjust_refund(delta)`](src/storage.rs#L294) journals the signed 32-bit
  adjustment from `gas::sstore`. `ctx.refund_counter()` reads the unsigned
  64-bit transaction total. Only [settlement](CONTROLLER.md#runner-contract)
  can turn this credit into returned gas.

For SELFDESTRUCT, reject a static frame or empty stack, then pass the low
160 bits of the popped word to [`ctx.selfdestruct`](src/account.rs).
The helper charges 5,000 gas, plus 2,600 for a cold beneficiary and 25,000
for sending a positive balance to a dead account. Exit immediately with
success on true or fault on false. A self-beneficiary keeps the balance
unless the contract was created in this transaction. Only a new contract
gets a journaled [deletion flag](https://eips.ethereum.org/EIPS/eip-6780).
The account and its code remain accessible until
[settlement](../../docs/review/evm-state.md#creation-and-storage-reset).

## Calls and creation

The [CALL and CREATE guide](CALL_HANDOFF.md) covers gas, entry effects,
precompile selection and deposit. Reuse the [continuation](src/calls.rs)
and [sealed images](CONTROLLER.md#code-loading-and-dispatch). The runner
supplies the [mapping to precompile handlers](CALL_HANDOFF.md#precompile-dispatch-contract).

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
[frame limit](src/hints.rs#L274) alone cannot model a failed call.

## Hashing and logs

Register [HASHING](src/keccak.rs) and the custom `keccak` permutation
outside the opcode range. `ctx.keccak256(range)` consumes a paid
`MemoryRange` in its owning frame. It returns the digest as a big-endian
EVM stack integer. Charge expansion once before calling.

Without a frame, create `evm::keccak::Keccak256::new(b)`. Feed canonical
256-bit words in byte order (first byte low) with
`update_words(b, &words, byte_len)` and a constrained 32-bit length.
For a streaming parser, use `Chunk::checked(b, word, n)` with a 6-bit
count from 0 to 32. This enforces zero unused bytes. Parse the same
`chunk.word()` and `chunk.len_bytes()` wires passed to `update(b, chunk)`.
Call `finish(b)` for bytes with the first byte low, or `finish_stack(b)`
for the big-endian integer. Both use Ethereum legacy Keccak padding.
See the [direct fixtures](../../examples/evm_code/program/src/lib.rs).

Register [logs::data_step](src/logs.rs), the two paid read workers and
`copy::copy_done` alongside the LOG opcodes. `ctx.emit_log(range, topics)`
captures the emitter, topics in pop order and exact memory bytes. The
controller journals the count and contents. A reverting ancestor also
discards successful descendants' logs. Check [static restrictions](https://eips.ethereum.org/EIPS/eip-214)
before emission.

On root success, read `ctx.log_count()` and `ctx.log_at(i)` before settlement.
Bind the emitter, topic count, topics, byte length and data to the receipt.
Indices start at zero. Data words store the first byte low and zero-pad only
the final partial word. A reverting or faulting root has an empty list.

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
  For a positive exponent the [EXP loop](OPCODES.md#exp-loop) spends
  one square per bit below the leading one and one additional multiply
  per set bit below it. The exit returns a single authenticated reply.
