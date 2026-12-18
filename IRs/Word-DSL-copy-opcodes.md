# Copy-opcode clients

## Operands and charge

MCOPY (0x5E), CODECOPY (0x39), CALLDATACOPY (0x37), and RETURNDATACOPY
(0x3E) consume destination, source, and byte count from three stack cells.
For a successful nonempty request the byte count is below 2²⁶. Its complete
copy price is 3 + 3·ceil(count / 32). This charge is deducted immediately,
before memory expansion and before any copy-engine visit.

RAM offsets used by successful execution are below 2²⁶. The required paid
extent is calculated from destination + count, or, for MCOPY, the larger of
the complete source and destination offsets plus count. Growth uses an
explicit `memory_expand` receipt. The within-paid path has no charging call.
The general cost difference is deducted immediately by that helper.

## Source interpretation

CODECOPY uses the current code owner and semantic code size. Calldata and
returndata use frame descriptors at keys 0x100 and 0x101. A descriptor contains
source owner, byte base, byte length, and source namespace in four limbs.
Its namespace is RAM 0 or immutable input 2, its endpoint cannot overflow,
and a nonempty descriptor cannot alias the current frame's writable RAM.

CODECOPY and CALLDATACOPY accept a complete 256-bit source offset. An offset
outside the logical source produces zero padding. The engine receives only
the valid prefix length and advances the source only by valid bytes.
RETURNDATACOPY instead checks that the complete source range fits the logical
returndata slice. This source-offset bound still applies when count is zero.

For MCOPY, direction is backward exactly when source < destination < source
+ count. The common engine then processes the highest unfinished bytes
first, preserving memmove behavior for overlapping RAM ranges.

## Fourteen source bodies

Each opcode has a within-paid body, a growing body, and one pessimistic body.
A pooled empty body serves MCOPY, CODECOPY and CALLDATACOPY, with its actual
opcode byte checked by the shared finite-set fragment. RETURNDATACOPY has a
separate empty body because it still reads and bounds its source offset.
This is 4·3 + 2 = 14 source bodies, using the existing chiplet registry.

Empty non-returndata copies authenticate the zero count without reading
irrelevant destination/source values or descriptors. They pay the base
three gas and return directly to execution control. Nonempty jobs issue the
common byte cursor and save packed execution control through `CopyProtocol`.
Only whole-copy completion restores that saved control.

## Pessimistic admission

The **performed** flag states that the current opcode passed gas, stack,
memory-quote, and, where applicable, returndata-range checks. It is a
canonical Boolean word, built from proved Boolean operations. Quote gas,
extent, and failure are explicit advice results authenticated by a
`memory_quote` receipt.

| Case | Current opcode's effects | Saved execution control |
| --- | --- | --- |
| Genuine failure | No copy; preserve incoming PC, height and paid extent | Clear gas and enter the shared fault target |
| Current opcode succeeds, fetched successor is undefined | Perform the actual copy and stack/extent/PC changes | Retain completed effects, clear gas, then enter the shared fault target |
| Current opcode succeeds, fetched successor is defined | Pessimistic body rejects | Use the successful body |

Failed jobs launch an explicit zero-byte cursor. They have no data history
interaction through the engine and complete at the next timestamp. A
successfully completed operation followed by an undefined byte is not
reinterpreted as an operation that never happened.

Operand histories advance only when their values justify the relevant
check. In particular CODECOPY authenticates its source stack operand even
though it has no calldata/returndata descriptor. Inactive histories are
identical receive/send pairs. All actual updates use the current opcode
clock and require strictly smaller old timestamps.

## Validation and sizes

All fourteen bodies compile from Lean to actual word images. Independent
integer and byte-array references cover 53 admitted connected jobs and four
rejected successful-defined-next pessimistic choices. The connected jobs
execute 249 copy-engine visits and use distinct resource owners per job.
Every internal cursor, pending record and completion is matched; public
boundaries retain only initial/final execution control and history endpoints.

One complete linked WHIR proof accepts these jobs, including charging-helper
receipts. A forged quote result remains admissible to the local caller but
is rejected by the complete linked proof. This validates the explicit call
boundary; it does not claim full-transaction or world-state equivalence.

The companion CSV records primary words, arithmetic image words and
unpadded linked image words for each body. Pessimistic bodies are larger and
reserved for rare failures or undefined successors. No proving-time result
is inferred from these static counts.
