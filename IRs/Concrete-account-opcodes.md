# Account reads and external code copies

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

The account components are finite PermCS circuits. They receive [execution control](Concrete-resources.md#execution-control), authenticate stack and account records through inline permutation ports, and return execution control or the shared fault continuation. EXTCODECOPY delegates byte movement to the [shared copy engine](Concrete-copy-opcodes.md#copy-handoff-and-completion). Account access does not invoke a separate KV read/write component.

## Account address

An account address is a 160-bit EVM address a. BALANCE, EXTCODESIZE, EXTCODEHASH and EXTCODECOPY pop a 256-bit operand x and use a = x mod 2¹⁶⁰. Its high 96 bits are ignored. SELFBALANCE uses the current context address, including the inherited storage address under DELEGATECALL.

Cold-frame field 0x102 contains that context address in bits 0–159, the transaction generation g in bits 160–223, the static-context bit in bit 224, and zeros in bits 225–255. These read operations are permitted in a static context. The frame producer must authenticate this field and propagate its generation and address correctly.

## Account fields

Account fields are KV records in namespace 16, with owner a, generation g, and the following 256-bit keys and values. All unused key limbs are zero.

| Key | Value |
|---:|---|
| 0 | Balance B, a 256-bit unsigned integer |
| 1 | Raw code hash H, a 256-bit Keccak digest |
| 2 | Metadata M = N + 2⁶⁴·K + 2¹²⁸·S + 2¹⁹²·E |

Here N is the account nonce, K is a code handle, S is the byte length of its raw code, and E is an account-existence bit. N, K and S fit 64 bits. E is zero or one, with the other 63 bits of its limb zero. The nonce bound is an explicit admitted-state requirement consistent with [EIP-2681](https://eips.ethereum.org/EIPS/eip-2681), rather than a truncation of the reference model's natural-number nonce.

E is a declaration fact about account existence; it is not an empty-account predicate. An absent account is declared with B = N = S = E = 0, K = 0 and H = Keccak(empty). An existing account can also have B = N = S = 0. Its existence bit does not change EXTCODEHASH's empty-account rule.

## Code handle

A code handle K names raw bytes in immutable memory namespace 5, owner K, starting at byte zero. Handle 0 is reserved for empty code. A nonempty handle must name exactly S bytes, and H must equal their Keccak hash. Existing empty code has S = 0, K = 0 and H = Keccak(empty).

Account declarations must bind B, N, E and H to the authenticated account state and bind K and S to the declared code bytes. Equal hashes alone must never allow two different byte strings to share a handle. Updating code, including contract creation, must preserve these relations. These authentication and update obligations are not implemented by the account-read components; metadata is not an independently trusted code oracle.

## Account warmth

Account warmth is a separate rollbackable KV entry in namespace 14, owner a, generation g, key 0. Its value is the 256-bit word zero or one. The access price is 100 for a warm address and 2600 for a cold address, following [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929). The transaction producer must establish the initial warm set, including the protocol-mandated initial addresses.

A completed cold access changes zero to one and appends an undo entry of kind 14. Its owner is a, generation is g, key is zero, and previous value is zero. The undo header packs a in bits 0–159, kind 14 in bits 160–191, and g in bits 192–255. Three journal cells in namespaces 8, 9 and 10 store the header, key and previous value at the same trail index. Their prior contents are authenticated and replaced at the opcode clock. channel flag 21 carries the trail head, which advances by one. This uses the same journal protocol as storage writes, without introducing another journal or service component.

Namespace 13 remains storage-slot warmth, with arbitrary 256-bit slot keys. Namespace 15 remains immutable original-storage values. Rollback must admit undo kind 14 explicitly, without admitting namespace 15. These account readers do not write namespace 16. The [CALL](Concrete-calls.md), [creation](Concrete-creation-launch.md) and [deployment](Concrete-creation-return.md) writers append explicit kind 16 undo records. Undo admits that kind explicitly, rather than widening a contiguous kind range. Root account/code authentication remains required.

## Account read command

BALANCE replaces the top stack word with B. EXTCODESIZE replaces it with S, zero-extended to 256 bits. Both charge the account access price and complete a warmth transition as described above. EXTCODEHASH uses the same access price and returns zero exactly when B = 0, N = 0 and S = 0; otherwise it returns H. In particular, an account with positive balance or a nonzero nonce with empty code returns Keccak(empty), not zero. This is the [EIP-1052](https://eips.ethereum.org/EIPS/eip-1052) empty-account distinction used by the project's reference step.

SELFBALANCE pushes B for the context address and charges exactly 5 gas. It neither reads nor updates account warmth and does not append a journal entry. Its stack-height precondition is h < 1024. The other read commands require 1 ≤ h ≤ 1024 and preserve h.

Successful components require sufficient gas, subtract the price immediately, advance the PC by one, authenticate the next instruction, and return the corresponding dispatch. The declaration/code invariants above are required incoming invariants, not EVM exceptional cases.

## External code copy command

EXTCODECOPY pops address, destination d, source offset s and byte count l in that order. The account access always happens, including l = 0. Let p be 100 or 2600 according to warmth, w the old paid extent, C(w) = 3w + floor(w²/512), and n = ceil((d + l)/32) when l > 0. Then w′ = max(w,n) and remaining gas is reduced by p + 3·ceil(l/32) + C(w′) − C(w). There is no additional three-gas opcode base. For l = 0, w′ = w and neither offset is used.

For l > 0, the source has namespace 5, owner K, base zero and length S. If s < S, the valid prefix has v = min(l,S − s) bytes and starts at s. Otherwise v = 0 and the physical address normalizes to S. The target receives the valid prefix followed by zero padding. The complete 256-bit source offset is considered before normalization; high source bits never alias a small offset. Padding does not authenticate nonexistent source bytes.

Successful nonempty copies check that d and l fit 26 bits. Paid memory fits 21 bits, and gas fits 32 bits under the strict initial gas ceiling 2³². The admitted frame invariant includes C(w) + remaining gas ≤ initial gas. General-growth components call `memory_grow` after the access and per-word charge, binding both returned gas and extent through its actual pure-call receipt. Existing-memory components check the required extent directly. Memory growth is charged immediately.

An empty successful component authenticates the zero length, account operand, context, warmth and next instruction. A cold empty copy also appends its warmth undo entry. It omits both offset reads and the unused account metadata read, and resumes directly without launching the copy engine.

Nonempty components emit channel flag 17 with whole-copy ticket equal to the input clock and engine clock equal to input clock + 1, and channel flag 7 with the saved post-opcode execution control. They use exactly the copy-engine cursor and closure fields described in the [copy handoff](Concrete-copy-opcodes.md#copy-handoff-and-completion). Immutable code copies always run forward.

## Pessimistic transition

One physical component handles pessimistic BALANCE, EXTCODESIZE and EXTCODEHASH transitions. It checks that the incoming dispatch is the unadorned opcode byte of one of those commands. It selects the appropriate result and activates only its required account-field reads. SELFBALANCE and EXTCODECOPY have their own pessimistic components.

A pessimistic component admits a real stack/gas/memory failure, or a completed command whose next instruction byte is undefined. A real failure preserves the old PC, stack height and paid memory and enters shared fault 65536 with zero gas. Account records used to establish a dynamic access price are authenticated even if the cold price is unaffordable. Account warmth is changed and journaled only when the command itself completes; the real-failure path exposes its already-reverted state. This matches the storage components' atomic exceptional transition and still requires the frame fault path to roll back prior effects of the frame.

A completed command followed by an undefined byte retains its stack/resource effects, warmth and journal update before entering the shared fault path. EXTCODECOPY completes its real byte-copy cursor before faulting. An actual copy failure emits an empty cursor and fault closure, retaining a fixed port shape. The `memory_quote` call receives zero when subtraction would underflow; its actual receipt binds the returned failure flag, gas and extent.

## Physical components

This family has sixteen physical components. BALANCE, EXTCODESIZE and EXTCODEHASH each have warm conformation 1 and cold conformation 2, plus their one shared pessimistic body. SELFBALANCE has conformation 1 and one pessimistic body. EXTCODECOPY has the following seven bodies.

| EXTCODECOPY conformation | Meaning |
|---:|---|
| 0 | Pessimistic, dynamic warm/cold |
| 1 | Warm, nonempty and already in paid memory |
| 2 | Cold, nonempty and already in paid memory |
| 3 | Warm, nonempty and general memory growth |
| 4 | Cold, nonempty and general memory growth |
| 5 | Warm, empty |
| 6 | Cold, empty |

The catalogue does not add components for invalid instruction bytes, code-source alignment, account read/write services or per-byte copying. Rare failure handling is shared; alignment and length reuse the existing resource engine.

### Measured entry costs

These are actual compiled Boolean rows for the component, before any child helper or copy-engine visits. General growth additionally visits `memory_grow` with 3,121 rows; the copy pessimistic body additionally visits `memory_quote` with 3,487 rows. The general growth helper remains marked **probably needs improvement** in the [efficiency review](Concrete-efficiency.md#general-growth-row-attribution).

| Command | Warm | Cold | Pessimistic |
|---|---:|---:|---:|
| BALANCE | 1,709 | 1,866 | Shared 4,382 |
| EXTCODESIZE | 1,517 | 1,674 | Shared 4,382 |
| EXTCODEHASH | 1,904 | 2,061 | Shared 4,382 |
| SELFBALANCE | 1,635 | — | 2,318 |
| EXTCODECOPY within paid extent | 2,711 | 2,839 | Shared 4,959 |
| EXTCODECOPY general growth | 2,687 | 2,815 | Shared 4,959 |
| EXTCODECOPY empty | 1,121 | 1,278 | Shared 4,959 |

Each shared pessimistic cost denotes one physical body, rather than a copy per table row. The longest tuple is fifteen words. Cold bodies add three journal-cell interactions and a journal-head transition to their warm body's resource shape; they do not add a data-structure service invocation.

## Input layout

The read-component physical input words are listed below. Fields unused by a body are pruned during compilation.

| Words | Meaning |
|---|---|
| 0–7 | Run, frame, code, clock, PC, remaining gas, stack height, code size |
| 8–11 | Next instruction word |
| 12–15 | Popped address operand |
| 16–19 | Context field 0x102 |
| 20–23, 24–27, 28–31 | Balance, metadata and raw hash |
| 32–43 | Reserved old journal-value hints; ignored |
| 44–47 | Prior destination stack word for SELFBALANCE |
| 48–55 | Previous address, context, balance, metadata, hash, journal, instruction and warmth timestamps |
| 56–61 | Warm bit, journal head, unused former next-dispatch slot, paid memory, shared pessimistic source byte, SELFBALANCE destination timestamp |

Head-receiving read bodies append previous frontier at word 62. Warm reads and SELFBALANCE keep the listed prefix. The [frontier ABI](Concrete-journal-frontier.md) specifies the exact set.

EXTCODECOPY uses this carrier layout instead.

| Words | Meaning |
|---|---|
| 0–11 | Same hot control and next instruction word |
| 12–27 | Address, destination, source and length operands |
| 28–31, 32–35 | Context and account metadata |
| 36–47 | Reserved old journal-value hints; ignored |
| 48–56 | Previous address, destination, source, length, context, metadata, journal, instruction and warmth timestamps |
| 57–63 | Warm bit, journal head, unused former next-dispatch slot, paid memory, expected helper gas, expected helper extent, expected helper failure |

Cold EXTCODECOPY and its shared fault body append previous frontier at word 64; warm bodies keep the listed prefix.

## Refinement statement and composition boundary

The intended local statement is: given valid incoming execution control, authenticated account and resource declarations, correctly initialized warmth and journal boundaries, and a valid shared copy-engine implementation, these components implement exactly the account-read or external-code-copy command above, with the specified gas, stack, memory, warmth, journal and fault effects. Active resource records advance their timestamp strictly; inactive pairs cancel unchanged.

The local statement assumes authenticated account fields, code manifests,
frame context, warmth and journal boundaries. These interfaces are supplied by
[account traversal](Concrete-trie-account-traversal.md),
[code manifests](Concrete-code-manifest.md), frame entry and root admission.
The [whole-message interface](Concrete-message-witness.md) exercises their
composition. General semantic refinement remains deferred until efficiency
review.
