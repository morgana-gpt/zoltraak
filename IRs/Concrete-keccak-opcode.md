# KECCAK256 memory-range component

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

This part of the [concrete catalogue](Concrete.md) implements opcode 0x20. It operates on the [execution control](Concrete-resources.md#execution-control), [stack history](Concrete-resources.md#memory-history) and a suspended view of the current frame's RAM. The [entry and resumption definitions](../ZoltraakEVM/ZkEvm/Circuit/KeccakOpcode.lean) are finite circuits with inline ports. Keccak-f remains the distinguished backend component; these components contain no Boolean implementation of its permutation.

## Definition 1. Requested byte range

The requested byte range has offset a and length L, taken from stack keys h − 1 and h − 2 respectively, where h is the incoming stack height. Its bytes are RAM[a], …, RAM[a + L − 1] in increasing byte-address order. RAM words use the [big-endian byte order](Concrete-control.md#sequential-code-word) used by EVM words. The answer is Ethereum Keccak-256 of those bytes, interpreted as one 256-bit EVM word. It replaces the length at key h − 2, and the resulting stack height is h − 1.

For L = 0 the answer is the constant 0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470. The offset is unused, including when its full 256-bit value is large. The empty component authenticates the zero length without reading the offset or RAM.

For L > 0 the admitted [gas and memory invariant](Concrete-resources.md#memory-expansion) bounds affordable offsets and lengths to 26 bits and paid memory to 21 bits. The successful components emit canonical stack values (a, 0, 0, 0) and (L, 0, 0, 0), with only 26 bits in the first scalar limb. Matching those records against the actual stack history checks the complete original EVM values. Unused high input bits are discarded by the circuit compiler; this check comes from resource equality, rather than a separate list of zero constraints. Checking only the isolated kernel without its stack boundary would not establish that equality.

The pessimistic component authenticates the complete original offset and length before using their values to justify a memory failure. Its [exceptional charge receipt](Concrete-resources.md#exceptional-charge-computation) contains both full EVM words, so a witness cannot manufacture a failure from an unrelated large offset.

## Definition 2. Immediate charge

The opcode charge before memory expansion is P(L) = 30 + 6·ceil(L / 32). Let o be the incoming paid word count and n = ceil((a + L) / 32) for a nonempty range. With C(w) = 3w + floor(w² / 512), the successful outgoing gas is g − P(L) − (C(max(o, n)) − C(o)). An empty range has no expansion charge. Every subtraction is checked before success; no deferred memory allowance is introduced.

The within-memory component checks n ≤ o. The growth component calls the shared `memory_grow` helper after subtracting P(L), and binds both returned gas and paid extent into its saved control. The helper is a separate component visit. Its measured 3,121 Boolean rows are additional to the entry component and remain subject to the [general-growth review](Concrete-efficiency.md#general-growth-row-attribution).

## Definition 3. Hash request and completion

A hash request is the tuple (32, run, ticket, start clock, source namespace, source owner, byte address, byte length). The opcode supplies the current frame's RAM namespace 0 and owner, ticket equal to the opcode clock, and start clock equal to the opcode clock plus one. The hash completion is (34, run, ticket, end clock, digest₀, digest₁, digest₂, digest₃, source namespace, source owner), with digest limbs in EVM low-limb-first order.

The [shared slice service](Concrete-keccak-slices.md) reads the source words, absorbs 136-byte blocks, inserts Ethereum Keccak padding and obtains the digest through distinguished Keccak-f calls. Its cursor uses private channel flag 33. No source buffer is copied for hashing. The caller keeps the source immutable until its matching completion. Completion explicitly binds namespace 0 and the saved frame. Composition requires unique (run,ticket,namespace,owner); KECCAK uses the unique opcode-control clock as its ticket for that frame. Different source owners may reuse a ticket. Repeated jobs for the same owner still need unique tickets because completion does not repeat address/length.

The [Rust hash coordinator](../src/programs/evm/hash_slices.rs) generates witness inputs for these components and their actual native receipts, evaluates their local equations, applies unchanged-value memory updates and closes the entire permutation equation against the request, completion and touched initial/final memory records. RAM words omitted from its input use declared zero initial values; immutable namespaces 2 and 5 require supplied words. Their authentication and declarations remain the caller's obligation.

For a nonempty length L, the service performs floor(L / 136) full-block visits and one padded final visit, including a padding-only visit for an exact multiple of 136. Thus it makes floor(L / 136) + 1 distinguished permutation calls. The empty opcode component bypasses the service entirely. The service's empty-request component is also available for dummy exceptional requests and returns the known empty digest without a permutation.

## Definition 4. Saved opcode control

The saved opcode control is (35, run, ticket, frame, code owner, PC, remaining gas, stack height, code size, paid memory words, next dispatch, performed). It is a private continuation produced by the entry component. `performed` is a Boolean established by that producer, rather than a public permission flag.

A nonempty successful entry writes zero at the eventual result stack key, emits the [hash request](#definition-3-hash-request-and-completion) and saves its post-charge control. The resumption component consumes both the saved control and matching completion, including literal source namespace 0 and source owner equal to that saved frame. It receives that exact zero stack record at the opcode clock, replaces its value with the digest at the end clock, and emits execution control at the end clock plus one. The result is written into an existing stack key, so no RAM/stack allocation is needed. The prior next-opcode fetch remains valid because the code is immutable.

The entry component supplies four conformations: within-memory, growth, empty, and one shared pessimistic case. The last follows the catalogue's [rare-fault dispatch policy](Concrete-resources.md#exceptional-opcodes-and-halt). If the current opcode completes but its next byte is undefined, it still computes and stores the real digest before entering shared fault with zero gas. If the current opcode itself fails, it preserves its incoming PC and stack height, emits an empty hash request, and makes the resumption stack pair cancel identically. Both cases share the same pessimistic component and resumption component. No component is registered for an undefined next byte.

## Definition 5. Physical components and cost

The opcode layer adds five physical component IDs. The shared slice service and the existing distinguished permutation are counted separately. These rows are actual compiler output for the entry/resumption matrices; they omit callee visits.

| Component | Boolean rows | Witness words | Extra callee visits |
|---|---:|---:|---|
| Within-memory entry, variant 1 | 1,202 | 35 | None |
| Growth entry, variant 2 | 1,178 | 36 | One `memory_grow` |
| Empty entry, variant 3 | 834 | 26 | None |
| Pessimistic entry | 2,071 | 58 | One `memory_quote` |
| Shared opcode resumption | 511 | 24 | None |

The normal nonempty entry uses two stack interactions and one raw-code interaction. The later resumption adds one stack interaction to replace its reserved zero. Hash source interactions and the final-padding helper are separate service costs. The generic unaligned final block is a known efficiency-review item; it does not repeat for every full rate block.

## Refinement statements

The intended statements are the following. They are obligations, with proofs deferred until efficiency review.

* **Slice service soundness.** A balanced owned execution between a [hash request](#definition-3-hash-request-and-completion) and completion, with valid source declarations and no concurrent source writes, returns Keccak-256 of exactly the requested bytes and preserves all source values.
* **Opcode soundness.** Under valid execution/stack/code histories and the admitted gas-memory invariant, every balanced entry/service/resumption execution implements the [requested byte range](#definition-1-requested-byte-range), [immediate charge](#definition-2-immediate-charge) and checked next dispatch, or the stated exceptional transition.
* **Opcode completeness.** Every admissible opcode transition has one of the four entry conformations and, when required, a service/resumption witness.
* **Resource bound.** A successful nonempty request of length L uses one entry, one resumption, one service begin, floor(L / 136) full visits, one final wrapper, one final-padding helper and floor(L / 136) + 1 distinguished Keccak-f visits. Growth additionally uses its single charge helper. Empty success uses one entry only.

Temporary witness executions exercise the actual matrices, native receipts and linked request/completion/stack boundaries. They do not replace these refinement proofs or establish complete EVM initialization, code authentication or finalization.
