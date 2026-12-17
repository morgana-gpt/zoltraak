# Memory load and store components

MLOAD, MSTORE and MSTORE8 access the current frame's byte-addressed RAM. Their
components combine the opcode checks, inline stack/RAM/code ports, immediate
gas charge and next dispatch. The [opcode guide](Concrete-opcodes.md) defines
the execution level and terminology.

Implementation: [Lean success bodies and registration](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/MemoryOpcodes.lean#L26-L141),
[Lean pessimistic body](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Fault.lean#L108-L206),
and [Lean memory-charge helpers](https://github.com/morgana-gpt/zoltraak/blob/616a93fb9ca0cbe40d3e58c32c65f54fd079d639/ZoltraakEVM/ZkEvm/Circuit/Memory.lean#L33-L139).
Their DSL bodies are generated from Lean through the
[shared lowering path](Concrete.md#implementation-sources).

## Memory operation

The top stack word is a byte offset a. For a store, the next stack word is
the value v. RAM is stored in namespace 0 under the frame's owner, as
256-bit words containing 32 bytes in EVM big-endian byte order.

| Opcode | RAM effect | Stack effect | Access length |
|---|---|---|---:|
| MLOAD | Read bytes a through a + 31 as a big-endian EVM word | Replace a with that word | 32 bytes |
| MSTORE | Replace bytes a through a + 31 with v's big-endian bytes | Pop a and v | 32 bytes |
| MSTORE8 | Replace byte a with v mod 256 | Pop a and v | 1 byte |

Bytes outside the store's requested interval are preserved. Resource
declarations establish zero initial RAM; expansion of the paid extent does not
need a separate zero-initialization loop at the opcode.

## Alignment

Let q = floor(a / 32) and r = a mod 32. Aligned MLOAD/MSTORE, where r = 0,
touch one backing RAM word. Unaligned word operations touch q and q + 1,
combining or masking their bytes with bounded selectors. A single
unaligned conformation handles every r from 1 through 31. MSTORE8 always
touches one backing RAM word and selects its byte using r.

MLOAD uses the [shared funnel window](../ZoltraakEVM/ZkEvm/Circuit/Copy.lean):
concatenate the two RAM words, shift left by 8r and select the upper 256 bits.
One window avoids two independent shifts followed by OR. Its conditional
fixed shifts run from 128 down to 8 bits, so unused intermediate outputs
prune before the final 256-bit selection.

MSTORE rotates v right by 8r once, using five fixed-rotation selector stages.
Let R be that rotated word and M the all-ones 256-bit word shifted right by
8r. It writes `first xor ((first xor R) and M)` and
`second xor ((second xor R) and not M)`. The masks are complementary, so the
same rotated value supplies both parts. At r = 0 the first mask covers the
whole word and the second covers none. The same constructions are inlined in
the shared pessimistic bodies; no helper component or visit is introduced.

MLOAD has one stack interaction and one instruction interaction; stores have
two stack interactions and one instruction interaction. Add one RAM
interaction for aligned word accesses or MSTORE8, and two for unaligned word
accesses. All are inline [history ports](Concrete-opcodes.md#resource-interaction),
not separate read/write component visits.

## Immediate gas and memory growth

Let w be the incoming [paid memory extent](Concrete-opcodes.md#opcode-step),
L the access length above, and n = ceil((a + L) / 32). Define
C(w) = 3w + floor(w² / 512) and w′ = max(w, n). A successful operation pays
exactly 3 + C(w′) − C(w) gas, immediately, and forwards w′ in execution control.

Each alignment case has three successful conformations:

| Case | Condition | Charge implementation |
|---|---|---|
| Within paid memory | n ≤ w | Subtract 3 gas; no charge-helper visit. |
| One-word growth | n = w + 1 | Subtract 3 gas, then call `memory_grow_one`. |
| General growth | n > w | Subtract 3 gas, then call `memory_grow` with the full offset and fixed access length. |

The growth cases overlap when n = w + 1; either witness must pay the same
exact charge. They are implementation alternatives, not different EVM results.
The returned gas and extent are bound by the actual pure-call receipt.

The admitted initial frame gas is below 2³², and the reachable invariant is
C(w) + remaining gas ≤ initial frame gas. Paid extents fit 21 bits. Successful
offset geometry fits 26 bits, checked before use; a large 256-bit offset cannot
be silently truncated into a small access. The general helper retains a
35-bit cost through affordability checking. Its quadratic term uses a
21 × 22-bit product. The [memory-expansion reference](Concrete-resources.md#memory-expansion)
gives the helper contracts.

## Pessimistic transition

One pessimistic component per opcode handles stack/gas failure, unaffordable
memory growth, or a completed access followed by an undefined opcode byte.
When base gas and stack checks pass, it authenticates the offset even if
`memory_quote` reports an expansion failure. A witness cannot invent a large
offset to justify a false exception.

RAM effects occur only when the access itself succeeds. The component
activates the second RAM interaction only for an unaligned word access. A
completed access followed by an undefined byte retains its actual effects
before dispatching shared fault. See the
[fault flow](Concrete-opcodes.md#execution-and-fault-flow).

## Component layout and costs

MLOAD and MSTORE each have six successful components: two alignment cases
times three growth cases. MSTORE8 has three successful components. Each
opcode also has one pessimistic component, giving 18 opcode components in
total. The five shared memory-charge helpers are counted separately.

These are local Boolean rows from the [cost catalogue](Concrete-costs.csv):

| Access | Within paid memory | One-word growth | General growth |
|---|---:|---:|---:|
| Aligned MLOAD | 1,039 | 987 | 757 |
| Unaligned MLOAD | 2,612 | 2,560 | 2,330 |
| Aligned MSTORE | 1,113 | 1,061 | 831 |
| Unaligned MSTORE | 2,920 | 2,868 | 2,638 |
| MSTORE8 | 1,910 | 1,858 | 1,628 |

Add 270 rows for a `memory_grow_one` visit or 1,967 for `memory_grow`.
Pessimistic bodies have 3,152 / 3,781 / 2,460 rows for MLOAD / MSTORE / MSTORE8,
plus a 2,292-row `memory_quote` visit. Lower local growth rows therefore do not
mean lower complete execution costs. General growth remains marked
**probably needs improvement** in the
[efficiency review](Concrete-efficiency.md#general-growth-row-attribution).

For MLOAD/MSTORE, suffixes 1/2 mean aligned/unaligned within memory; 3/4 mean
aligned/unaligned one-word growth; 5/6 mean aligned/unaligned general growth.
MSTORE8 suffixes 1/2/3 mean within/one/general. These are local names, not
dispatch bytes or channel flags.

## Fixed-offset comparison and transport

An earlier unregistered measurement, before execution padding and the current
affine-folding pass, of fixed offsets 1, 16 and 31 gives 1,389 rows
for within-memory MLOAD and 1,463 for MSTORE, versus 2,877 and 3,185 with the
then-current variable-offset constructions. The table above gives the current
catalogue; this earlier fixed-offset experiment was not rerun for this snapshot. The fixed candidates use 45/51 witness
words instead of 69/78. They retain the same accesses and visit counts.

Full specialization would replace twelve successful MLOAD/MSTORE bodies by
192: thirty-two offsets times three growth cases times two operations. The
whole memory opcode family would grow from 18 to 198 physical IDs, including
the unchanged MSTORE8 and pessimistic bodies. Representative fixed-offset
terms imply roughly 1.05 million additional static matrix terms after the
variable-window improvements. This expansion is not registered. Choosing a
few offsets or merging read/write bodies requires workload and backend
measurements rather than multiplying every conformation automatically.

The following tuple-word totals count sends plus receives for resource
histories, excluding the two execution-control tuples. Each history pair
has eighteen words. Fixed offsets have exactly the same totals.

| Successful access | Stack words | RAM words | Instruction words | Total |
|---|---:|---:|---:|---:|
| Aligned MLOAD | 18 | 18 | 18 | 54 |
| Unaligned MLOAD | 18 | 36 | 18 | 72 |
| Aligned MSTORE | 36 | 18 | 18 | 72 |
| Unaligned MSTORE | 36 | 36 | 18 | 90 |
| MSTORE8 | 36 | 18 | 18 | 72 |

Within paid memory, one opcode visit suffices. One-word growth adds one
`memory_grow_one` visit and fourteen tuple words across its matched call
receipt; general growth adds one `memory_grow` visit and twenty-eight words.
Add the two [execution-control tuples](Concrete-resources.md#execution-control)
for the complete transport cost. The pessimistic bodies retain their fixed
port layouts, with inactive history pairs cancelling as documented; their
`memory_quote` call adds one visit and thirty tuple words.

## Refinement boundary

The intended theorem relates balanced opcode and charge-helper visits to the
exact byte update, stack change and immediate gas formula above. It assumes
valid frame declarations, zero initial RAM, incoming control, stack/code
histories and the gas-memory invariant. Their initialization and preservation
belong to the enclosing frame protocols. General refinement remains deferred
as described in the [opcode guide](Concrete-opcodes.md#costs-and-proof-status).
