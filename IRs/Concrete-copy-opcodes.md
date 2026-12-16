# Copy opcode entry components

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

The [copy opcode components](../ZoltraakEVM/ZkEvm/Circuit/CopyOpcodes.lean) implement MCOPY, CODECOPY, CALLDATACOPY and RETURNDATACOPY at the entry to the shared resource-copy engine. They are finite circuits with explicit stack, instruction and cold-frame memory records. Incoming [execution control](Concrete-resources.md#execution-control) supplies the frame identifiers, clock, gas and stack height. The engine's existing alignment and fragment components perform the byte movement. EXTCODECOPY uses the same engine after the separate [account-access path](Concrete-account-opcodes.md#external-code-copy-command).

## Copy command

The destination d, source offset s and byte count l are the three popped EVM words, in that order. Let w be the current paid memory extent in words and C(w) = 3w + floor(w²/512). The fixed and copy charges are p = 3 + 3·ceil(l/32).

A successful entry requires a current stack height h satisfying 3 ≤ h ≤ 1024. The incoming frame invariants include C(w) + remaining gas ≤ initial frame gas < 2³² and zero values in RAM that has never been written. Memory histories and the frame constructor must establish those invariants.

For l > 0, MCOPY requires n = ceil((max(d,s) + l)/32) words; the other three commands require n = ceil((d + l)/32). The resulting paid extent is w′ = max(w,n), and remaining gas becomes g′ = g − p − (C(w′) − C(w)). Every subtraction is immediate. A component with an unaffordable price rejects its successful conformation. There is no deferred memory allowance or later settlement.

The admitted profile has initial frame gas < 2³². Successful nonempty ranges have 26-bit byte operands and 21-bit paid extents. The components check the other bits of the original 256-bit destination and length, and MCOPY's original source. Source offsets for immutable slices remain unrestricted EVM words: a large CODECOPY or CALLDATACOPY source offset produces zero padding rather than a truncated address.

## Source slice

CODECOPY uses raw code in memory namespace 5, owned by the current code identifier, with base zero and size from execution control. CALLDATACOPY uses cold frame field 0x100. RETURNDATACOPY uses cold frame field 0x101. Each descriptor contains four 64-bit limbs: source owner, byte base, byte size and source namespace. Namespace 0 is a suspended or retired frame's RAM; namespace 2 is immutable input data.

An active descriptor must have namespace 0 or 2 and base + size < 2⁶⁴. A nonempty RAM descriptor must have a source owner different from the current writable frame. Empty descriptors may normalize to owner zero, base zero, size zero and namespace zero. This exception permits the initial empty return-data view even when the current frame identifier is zero.

The frame constructor must bind these descriptors to the admitted input or returned data and keep their bytes immutable while a copy runs. In particular, descriptor size must agree with CALLDATASIZE or RETURNDATASIZE. These are context-management obligations, rather than values guessed by the copy component.

## Padded copies

For CODECOPY and CALLDATACOPY, let S be the logical source size. If s < S, the valid prefix has v = min(l,S − s) bytes and starts at physical byte base + s. Otherwise v = 0 and the physical address normalizes to base + S. The target receives the v valid bytes followed by l − v zero bytes.

The source's high 192 offset bits are checked before a 64-bit address is used. A large offset therefore enters the all-padding case. A descriptor's checked end prevents physical-address overflow. The shared engine requests a second source word only when source-byte-offset + valid-prefix-bytes crosses the word boundary. Padded bytes do not cause source accesses.

## Strict return-data bounds

RETURNDATACOPY requires s + l ≤ S in natural-number arithmetic. This includes l = 0: s > S is an exception even though no bytes would be written. Its empty component authenticates both the source offset and the return descriptor. The empty components for MCOPY, CODECOPY and CALLDATACOPY ignore both offsets and do not read an unused calldata descriptor.

For an affordable nonempty copy, l fits 26 bits. The strict check rejects nonzero high source bits and compares the complete 65-bit sum of the low source offset and length with the 64-bit source size. Its carry is retained. A count outside the affordable range is rejected by the memory quote before a successful operation is admitted.

## Conformation

Each opcode has an existing-memory conformation, a general-growth conformation and one pessimistic component. Existing-memory components check n ≤ w directly. Growth components call `memory_grow` after subtracting p, binding both the resulting gas and the resulting extent through the ordinary pure-function call receipt. The internal expected gas field alone is not an acceptance condition: the surrounding PermCS must balance the receipt with the actual callee visit.

The zero-length MCOPY, CODECOPY and CALLDATACOPY transitions share one physical component. Its canonical computed input dispatch is the actual opcode byte, checked to belong to that three-opcode family. It authenticates a zero length through the stack record and performs the common three-gas, three-pop transition. RETURNDATACOPY has a separate zero-length component because its source bound remains observable.

| Physical conformation | Meaning |
|---:|---|
| 0 | Pessimistic component for that opcode |
| 1 | Nonempty range already inside paid memory |
| 2 | Nonempty range growing paid memory |
| 3 | Empty transition; three opcodes share one physical body |

This gives fourteen physical components: eight nonempty successful components, four pessimistic components and two empty components. These IDs do not depend on byte length or alignment. Every alignment uses the same previously registered resource-copy engine.

### Measured entry costs

These are actual compiled Boolean rows for the entry component alone. The growth path additionally visits `memory_grow` with 3,121 rows; the pessimistic path additionally visits `memory_quote` with 3,487 rows. Subsequent copy-engine visits depend on length and alignment and are separate from these fixed entry costs. The general memory-growth multiplier remains marked **probably needs improvement** in the [efficiency review](Concrete-efficiency.md#general-growth-row-attribution).

| Opcode | Existing paid memory | General growth | Pessimistic |
|---|---:|---:|---:|
| MCOPY | 2,149 | 2,125 | 2,688 |
| CODECOPY | 2,236 | 2,212 | 2,608 |
| CALLDATACOPY | 2,875 | 2,851 | 3,379 |
| RETURNDATACOPY | 2,877 | 2,853 | 3,355 |

The shared empty-family component has 841 rows. Strict empty RETURNDATACOPY has 1,670 rows. The longest tuple is fifteen words, so these components do not increase the current library's 52-word maximum tuple. The entry components use three operand interactions and one instruction interaction; descriptor-based commands also use one cold-frame interaction. Empty-family entries only authenticate the zero length and next instruction. Empty RETURNDATACOPY also authenticates its source offset and return descriptor.

## Copy handoff and completion

A nonempty successful component authenticates the three stack values and next instruction word at the incoming clock t. It emits a byte-copy cursor on channel flag 17 and saved execution control on channel flag 7. The whole-copy ticket is t, and the initial copy clock is t + 1. MCOPY chooses backward copying exactly when d > s and d < s + l; otherwise it chooses forward copying. Immutable-source commands always choose forward copying and provide the valid-prefix length separately.

The cursor fields after channel flag 17 are run, whole-copy ticket, clock, source namespace, source owner, source byte address, target owner, target byte address, remaining bytes, valid source bytes and direction. channel flag 7 carries run, whole-copy ticket, next dispatch, frame, code, next PC, remaining gas, resulting stack height, code size and paid memory extent.

The resource engine completes on channel flag 6 with run, whole-copy ticket and final clock. `copy_resume` joins that completion with channel flag 7 and restores execution control at the engine's final clock. The saved context cannot resume from an intermediate batch completion because the engine gives subjobs separate tickets.

A successful empty component returns directly to execution control after authenticating its required records. It does not launch a data-copy loop.

## Pessimistic transition

The pessimistic component admits an actual stack, gas, memory or return-data-bound failure. It also admits an operation that completes but whose next instruction byte is undefined. There is one such component per opcode, independent of alignment or growth.

The length is authenticated before using it to justify a dynamic copy-price or memory failure. A destination needed by the memory quote is authenticated even if expansion fails. MCOPY likewise authenticates its source before the max-range quote. Strict return-data failures authenticate both the logical source offset and descriptor. Underflowed or inactive chargeable gas is replaced with zero before calling `memory_quote`.

On an actual failure, the component emits an empty cursor and a fault closure. The closure preserves the old PC, height and paid extent and has zero remaining gas. On a completed operation with an undefined following byte, it emits the real cursor and faults only after the copy completes. Both cases enter the single existing shared-fault label 65536. No undefined-byte component or conditional creation of a second resource token is needed.

## Input layout

All components use the following carrier layout; fields unused by a particular conformation are pruned from its compiled witness.

| Physical 64-bit input words | Meaning |
|---|---|
| 0–7 | Run, frame, code, clock, PC, remaining gas, stack height, code size |
| 8–11 | Next instruction word |
| 12–15 | Destination EVM word |
| 16–19 | Source EVM word |
| 20–23 | Length EVM word |
| 24–27 | Immutable slice descriptor |
| 28–32 | Previous timestamps of destination, source, length, descriptor and instruction records |
| 33–34 | Unused former next-dispatch slot and current paid memory extent |
| 35–37 | Expected gas, paid extent and failure bit returned by the charge helper |
| 38 | Source dispatch label for the shared empty family |

## Refinement statement and composition boundary

The intended local statement is: given valid incoming execution control, authenticated operand/resource records, a well-formed immutable descriptor where required, and a valid implementation of the resource-copy engine, the combined components produce exactly the byte-copy command described above, charge the exact fee, and emit its corresponding next execution control or shared fault.

For MCOPY the source bytes are read from the incoming memory snapshot, including overlap. For immutable copies the selected source bytes remain unchanged, and zero padding or strict bounds follow the source kind. Outside the requested target interval memory is unchanged. The stack height decreases by three on a completed command. All active records obey strict timestamp ordering, and the engine's final clock is the resumed execution clock.

The refinement statement and preservation of the descriptor/frame invariants
remain proof obligations. EXTCODECOPY's account access is implemented by the
[account family](Concrete-account-opcodes.md), and enclosing code/state
producers supply authenticated declarations. The
[whole-message interface](Concrete-message-witness.md) composes the implemented
families; its execution evidence does not replace the general refinement proof.
