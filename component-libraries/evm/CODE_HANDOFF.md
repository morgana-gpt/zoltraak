# Osaka handoff · Keccak, code loading and JUMPDEST

Please implement the three pieces below, including the code access hooks
they need. The state team will supply authenticated account fields and
review the integration. You can test with an expected hash supplied by a
fixture now.

## Where the bytes come from

| Use | Source | What the circuit must bind |
| --- | --- | --- |
| Load existing account code | Nondeterministic advice | Hash the bytes, compare with the account's expected code hash and publish those same bytes in code ROM. |
| Load code already in memory | A paid frame memory range | Publish exactly that slice. Return its computed hash when the caller needs it. |
| Execute KECCAK256 | A paid frame memory range | Push the digest. No code image is created. |
| Hash an encoded state trie node | Nondeterministic advice | Let the future parser consume the exact bytes and length that were hashed. |

For existing code, a single pass is enough. For each witnessed chunk, feed
the same wires to Keccak, the ROM writer and the jump scanner. The loader
can do this without staging bytes in frame RAM or reading ROM back. The
state team authenticates the **expected** hash. The loader enforces equality
before handing out the image. Never accept an independent copy of the code
or a second advice digest as evidence of that equality.

## 1. Reusable Ethereum Keccak-256

Build one incremental sponge around [`Builder::keccak_f`](../../src/dsl/build/custom.rs#L91).
That port only permutes 1600 bits. Use Ethereum's [legacy Keccak padding](https://github.com/paulmillr/noble-hashes/blob/main/src/sha3.ts#L420)
and a 136-byte rate. XOR `0x01` into the first unused byte and `0x80` into
byte 135. With one byte free those combine to `0x81`. A full last block
still needs a padding block.
Hash exactly the logical length, including any real trailing zero bytes.

Expose [`ctx.keccak256(range)`](HELPERS.md#hashing-and-logs) for RAM.
Also let a caller feed witnessed chunks and a constrained length without
an EVM frame. The state parser should be able to use the same chunk wires
or a handle bound to them. Keep the chunk API independent of gas, ROM and
trie encoding. Document byte order at the digest and stack boundaries.

## 2. Code images, jump tables and fetch

Implement [`CodeLoader` and `CodeReader`](src/code.rs) following the
[publication contract](CONTROLLER.md#code-loading-and-dispatch).
Provide entry points for advised code with an expected hash and for a
memory slice. Make the sealed image ID, logical length and digest available
to the caller. Keep the account-to-image binding outside the loader.

- Seal a fresh nonzero block-wide image ID once. Prove consecutive words,
  exact word count and zero unused bytes. Byte zero is in the low eight bits
  of a ROM word. Empty code has zero words. IDs survive reverts.
- Bind the length and jump table to that image. Enforce publication before
  reads and close the resource histories. [`Catalog::publish`](src/boundary.rs)
  currently preloads raw words at time zero. Dynamic publication needs the
  [write-once guarantees](CONTROLLER.md#write-once-rom).
- Scan in byte order, carrying any [PUSH payload](https://github.com/ethereum/go-ethereum/blob/master/core/vm/analysis_legacy.go)
  remaining across word boundaries. Only mark `0x5b` at instruction starts.
  In `61 5b 00 5b`, only byte 3 is a valid destination.
- Wire [`OpcodeRunner::next_at`](src/opcode.rs) to fetch at the supplied byte
  PC, set the instruction and dispatch once. Out-of-range fetch yields STOP.
  Supply the [code helpers](HELPERS.md#code-and-environment) for logical size,
  right-zero-padded PUSH immediates and full-width jump validation. Expose an
  authenticated [ROM view](src/bytes/read.rs#L152) for [CODECOPY](src/bytes/copy.rs).

This unlocks PUSH1–PUSH32, CODESIZE, CODECOPY, JUMP and JUMPI. Their opcode
bodies can follow separately.

## 3. KECCAK256 opcode

Register `0x20` in the [Osaka registry](src/opcodes/mod.rs). Check stack
depth, pop offset then length, charge [30 base and 6 per rounded word](https://github.com/ethereum/go-ethereum/blob/master/params/protocol_params.go)
with `try_charge` and `try_charge_words`, then use [`try_memory_range`](src/bytes.rs)
to pay for expansion once. Hash the range, push the digest and call
`ctx.next()`. Route stack and gas failures to `Outcome::Fault`. Register
Keccak and any worker IDs above 255 in the [test registry](tests/osaka.rs).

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

Please leave trie parsing, account authentication and rollback, `EXTCODE*`,
deployment policy, precompile dispatch and compiler work to the other track.
