# Osaka Keccak, code loading and JUMPDEST

The [code loader](src/code.rs) seals images used by opcode fetch, jumps and
code copies. It shares the [incremental Keccak implementation](src/keccak.rs)
with the state walker and the KECCAK256 opcode.

## Where the bytes come from

| Use | Source | What the circuit must bind |
| --- | --- | --- |
| Load existing account code | Nondeterministic advice | Hash the bytes, compare with the account's expected code hash and publish those same bytes in code ROM. |
| Load code already in memory | A paid frame memory range | Publish exactly that slice. Return its computed hash when the caller needs it. |
| Execute KECCAK256 | A paid frame memory range | Push the digest. No code image is created. |
| Hash a state trie node | [Paired walk](src/trie/mod.rs) | Encode the authenticated fields and child references as RLP and hash those exact bytes. |

Each witnessed code chunk feeds Keccak, the ROM writer and the jump
scanner. The state walk authenticates the expected digest. The loader
checks equality before returning a sealed image. Publication survives
rollback. The account journal determines which digest is live.

## 1. Reusable Ethereum Keccak-256

The [incremental sponge](src/keccak.rs) wraps a 1600-bit permutation with
a 136-byte rate. Ethereum padding XORs `0x01` into the first unused byte
and `0x80` into byte 135. With one byte free those combine to `0x81`.
A full last block needs a separate padding block. The input length
includes real trailing zero bytes.

Use [`ctx.keccak256(range)`](HELPERS.md#hashing-and-logs) on a paid memory
range. For a streaming caller use `Chunk::checked` and `Keccak256::update`.
Words carry the first byte low. Use `finish` to preserve that order or
`finish_stack` for the big-endian EVM integer.

## 2. Code images, jump tables and fetch

[`CodeLoader` and `CodeReader`](src/code.rs) share the
[publication contract](CONTROLLER.md#code-loading-and-dispatch).
`load_advised_code` checks an account digest. `load_memory_code` seals a
paid memory range. Root creation uses `load_init` on the transaction input.
Each returns an image ID, logical byte length and digest.

- The loader seals each new nonzero image ID once. The seal binds the
  exact word count, zero unused bytes, length and jump table. Empty
  code has zero words. The [ROM history](CONTROLLER.md#write-once-rom)
  enforces publication before reads.
- The scanner carries the count of remaining PUSH payload bytes across
  word boundaries. Only instruction starts can be jump destinations.
  In `61 5b 00 5b`, only byte 3 is a valid destination.
- The [transaction instruction ROM](CONTROLLER.md#transaction-instruction-rom)
  authenticates the supplied byte PC and executes PUSH during fetch.
  Out-of-range fetch yields STOP. CODECOPY continues to use raw code bytes.
  Follow the [closing rules](CONTROLLER.md#code-loading-and-dispatch) for
  the selected runner.

## 3. KECCAK256 opcode

The [0x20 handler](src/opcodes/mod.rs) pops offset then length, charges
30 gas plus 6 per rounded word and calls `try_memory_range` to pay for
expansion once. It pushes the digest and advances. Stack and gas failures
exit the frame with `Outcome::Fault`.

## Review checklist

- Compare advice and unaligned RAM against independent Ethereum vectors at
  lengths 0, 1, 31, 32, 33, 135, 136, 137 and 272. Test a real trailing zero.
- Exercise empty code, a PUSH crossing a word, a truncated PUSH32, a jump into
  immediate data, a high destination limb and fetch past the end.
- Show that a wrong expected hash, changed ROM word, inconsistent length,
  forged jump flag or read before sealing fails validation.
- Check zero length with a huge offset, exact gas and one gas short. Follow
  the [opcode checklist](OPCODES.md#handoff-checklist). Report which tests ran
  witness generation and constraints and which only previewed a DAG path.
