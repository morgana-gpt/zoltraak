# SHA3 and the big-endian sponge

This experimental source leaf defines SHA3 (opcode 0x20) and the resource protocol that hashes an actual byte range. SHA3 consumes an offset and length from the current frame's stack, immediately pays thirty gas plus six gas per rounded 32-byte word and any memory expansion, reserves its result cell, and suspends. The sponge reads the requested bytes from the real resource history, applies Ethereum Keccak padding and the inline big-endian Keccak-f operation, and returns the digest to that reserved stack cell. Successor execution resumes only after that completion.

The current checkpoint has passed Lean compilation, JSON export and fixed-registry layout construction. Connected execution and byte-reference proof validation are pending. No transaction, state-root, code-hash or initial-resource admission is claimed by this source-only checkpoint.

## Owned messages

A hash request is `[32, run, ticket, clock, namespace, owner, address, length]`. Nonempty requests admit the complete 64-bit address-plus-length sum and exactly namespaces 0 (RAM), 2 (immutable input) or 5 (code ROM). An empty request does not read its source. Requests must be uniquely owned; declaring another request with the same job identity is not a freshness mechanism.

A BE cursor is `[118, run, ticket, clock, namespace, owner, address, remaining] ++ state[25]`. The cursor is private to the begin/absorption chain. All state words are byte-reversed Keccak lanes in unchanged x + 5y lane order. The legacy little-endian cursor 33 is unchanged. A completion is `[34, run, ticket, clock, digest[4], namespace, owner]`; its EVM little-endian digest limbs are output lanes 3, 2, 1, 0, without byte swaps.

SHA3 suspends using `[117, run, ticket, dispatch, frame, code, pc, hot, code_size, performed]`. Its request ticket is the actual opcode timestamp. The performed bit is derived from real gas, stack and memory-quote checks. A failed source operation hashes the empty range and uses the same resume protocol, with an entirely zero unused stack interaction. A completed operation with an undefined successor retains its actual gas/memory/stack effects until digest completion and then enters the shared fault handler.

## Absorption and padding

Nineteen sponge bodies implement two begin cases, four full-block alignments, twelve tail bucket/alignment cases and a zero-data padding block. Four public whole-limb alignments replace thirty-two byte alignments. One checked residual-byte mask is shared across the full window. Optional resource reads mask every tuple coordinate, including namespace, owner, index, both timestamps and payload; only masked payloads enter the data path. Inactive raw timestamps and payloads may be arbitrary.

The rate is 136 bytes. Tails use complete bounds 1–32, 33–64 or 65–135 before folding complete or absent lane flags. The BE suffix is constructed algebraically from a full-lane prefix mask and one partial-byte mask; the final rate byte is XORed with 0x80. A 135-byte remainder receives 0x81 in its last byte. A message of exactly 136 bytes requires a full block followed by a separate zero-data padding permutation. The operation exposes only 25 input and 25 output lanes; the compiler owns the 25 hidden BE midpoint words.

## Complete memory admission

Optimistic nonempty SHA3 binds zero upper EVM limbs and bounded complete offset/length values to its actual stack histories. Its growing case binds a genuine `memory_expand` receipt, including the complete computed required extent.

The pessimistic body authenticates all four offset and length limbs and calls the actual `memory_quote` helper. Only a funded successful quote authorizes a performed operation. Its existing successful nonempty geometry contract bounds complete offset/count values to 26 bits and the paid extent to 21 bits. Consequently the preliminary low-bit price becomes the complete price before it authorizes execution. A failed quote never authorizes truncated geometry. Empty ranges preserve the existing arbitrary-offset behavior and do not read the offset cell.

## Current complete source layouts

Counts include source inputs, compiler auxiliaries, bounds, timestamp checks and whole-tuple masks. Arithmetic image words are derived public affine port images, not extra primary commitment words. Resource and call receipts are additional protocol views.

| Body | Primary words | Arithmetic image words |
| --- | ---: | ---: |
| Begin empty / nonempty | 6 / 11 | 0 / 21 |
| Full block, alignments 0–2 | 157 | 251 |
| Full block, alignment 3 | 175 | 294 |
| Tail 1–32 bytes | 137 | 226 |
| Tail 33–64 bytes | 152 | 260 |
| Tail 65–135 bytes, alignments 0–2 | 209 | 411 |
| Tail 65–135 bytes, alignment 3 | 227 | 456 |
| Zero-data padding block | 82 | 80 |
| SHA3 empty / within / grow | 28 / 43 / 45 | 74 / 134 / 137 |
| SHA3 pessimistic | 111 | 303 |
| SHA3 resume | 28 | 60 |

These are the full source totals; the earlier design plan's smaller core estimates omitted header checks, timestamp ordering and optional-read masking. No prover timing is claimed here. The experimental BE backend retains its explicit batch capacity of at most 2²⁰ permutation invocations.
