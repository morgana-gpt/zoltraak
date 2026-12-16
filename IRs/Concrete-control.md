# Concrete stack, control and environment components

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

This part of the [component catalogue](Concrete.md) consists of fixed Boolean circuits with explicit permutation ports. It implements individual opcode transitions. The [execution control](Concrete-resources.md#execution-control) tuple supplies PC, gas, stack height, frame/code identifiers and the paid memory extent. The entry, frame manager and authenticated code loader must establish the initial resources. [Root setup](Concrete-root-admission.md), [root entry](Concrete-root-call-entry.md), [settlement](Concrete-root-settlement.md) and [auxiliary declarations](Concrete-root-auxiliary.md) provide those enclosing interfaces.

## Opcode family

An **opcode family** is a set of related opcode bytes implemented by a
parameterized operation. For example, DUP1 through DUP16 select different
stack depths in the same operation. A component checks that its dispatch byte
belongs to the family and derives the parameter from that byte. Separate
[conformations](Concrete-opcodes.md#conformation) can implement success and
failure cases. Every conformation for an opcode consumes the same byte; the
witness chooses a component whose constraints accept that byte and case.

The private execution-control channel reserves ordinary bytes 0–255 and the separate shared-fault label 65536. A physical component ID is the index of its actual matrix in the catalogue. These IDs are distinct from the dispatch labels carried in execution control. The predecessor emits its actual fetched byte directly, with no guessed conformation field or next-label equality/range guards.

The label is witness-dependent data in a PermCS control message. A shared handler checks its allowed label family; keeping its matrix ID fixed does not remove that dependence. Thus this sharing uses PermCS expressiveness beyond an RCS interface with witness-independent call sets. It is not presented as coming directly from that restricted RCS → PermCS lowering. [Pure-helper calls](Concrete.md#constraint-system-level) instead use fixed physical callee IDs. This is a distinction between interfaces, with no proposed restriction or removal of opcode sharing.

| Operation | Opcode bytes | Normal physical components | Pessimistic physical components | Parameter |
|---|---|---:|---:|---|
| DUP | 0x80–0x8f | 1 | 1 | Depth 1–16 |
| SWAP | 0x90–0x9f | 1 | 1 | Depth 1–16 below the top |
| Hot getters | 0x38, 0x58, 0x59, 0x5a, 0x5f | 1 | 1 | CODESIZE, PC, MSIZE, GAS or PUSH0 |
| POP | 0x50 | 1 | 1 | No value read |
| JUMPDEST | 0x5b | 1 | 1 | One-gas sequential transition |
| PUSH | 0x60–0x7f | 2 | 1 | Immediate width 1–32 |
| JUMP | 0x56 | 1 | 1 | Unconditional target |
| JUMPI | 0x57 | 1 | 1 | Target and condition |
| Environment getters | Fifteen bytes listed below | 1 | 1 | Authenticated field key |
| BLOCKHASH | 0x40 | 1 | 1 | Full-width block number |
| BLOBHASH | 0x49 | 1 | 1 | Full-width blob index |
| CALLDATALOAD | 0x35 | 1 | 1 | Full-width byte index |

The isolated execution-padding measurement gives 778 normal rows for DUP, 855 for SWAP, 2,521 for the one-word PUSH path, 5,701 for generic PUSH, 683 for JUMP, 1,409 for JUMPI and 853 for the environment getter family. This comparison keeps the original control transport fixed; [the padding cost attribution](Concrete-execution-padding.md#isolated-measured-cost) separates preparation from fetch savings. Pooling PUSH widths reduces physical IDs and introduces a variable-width shifter; this is an explicit cost tradeoff for review.

This stack, control and environment group uses 25 physical components for 91 opcode bytes. Together with the arithmetic, memory/hash, copy, storage, account, call, creation and terminal bodies, the catalogue has bodies for all 149 declared opcode bytes in its declared EVM profile. This is coverage of concrete bodies, not a completed EVM refinement proof.

## Stack depth

Stack depth counts from one at the current top. If the height is h, DUP at depth d reads key h − d and writes the copied value to key h. It requires 1 ≤ d ≤ h < 1024 and increases the height by one. SWAP at depth d exchanges keys h − 1 and h − 1 − d. It requires 1 ≤ d < h ≤ 1024 and preserves the height. The [DUP/SWAP components](../ZoltraakEVM/ZkEvm/Circuit/Stack.lean) derive d from four checked dispatch bits. Their data movements are affine wiring.

POP requires h ≥ 1 and decreases the height without reading the discarded value. The backing stack word remains available for the frame's closing declaration. A later push overwrites it through the ordinary memory history. The hot getter component pushes the current code size, opcode PC, 32 times the paid memory word count, post-charge remaining gas, or zero. It does not read cold context for those values.

## Sequential code word

A sequential code word contains 32 bytes of the [authenticated padded execution view](Concrete-execution-padding.md#definition-1-semantic-code-and-execution-view) in big-endian byte order. It uses namespace 5 of the [memory history](Concrete-resources.md#memory-history), owned by the code identifier. Sequential opcode fetches now read this namespace directly. Instruction-start correctness is an invariant established by entry dispatch, immediate widths and validated jumps.

### PUSH immediate

The immediate width k is one plus the low five bits of the checked PUSH opcode. Let p be the input PC, which points just after that opcode. The result is the next k bytes interpreted as a big-endian integer, with missing bytes replaced by zero. The next opcode is fetched at p + k and outgoing PC is p + k + 1.

The [one-word PUSH component](../ZoltraakEVM/ZkEvm/Circuit/Push.lean) requires both the immediate and the following opcode to lie in the same existing code word. It combines one variable shift with a checked low-byte mask. It uses one code interaction and one stack write.

The generic PUSH component reads at most two neighboring execution words. It takes exactly k immediate bytes and selects the next opcode from those same words. The code loader authenticates zero bytes through N+32, so a truncated immediate and its successor use those real padding histories. No semantic-length comparator or truncation mask is repeated at the opcode visit. Only an unused second word, or a genuine source failure, cancels its read pair. The pessimistic component has the same bounded data path and enters shared fault only for a real stack/gas failure or an undefined next opcode.

## Jump-destination bitmap

A jump-destination bitmap word stores 32 flags in its low 32 bits. Flag j says that code byte 32i + j is an instruction-start JUMPDEST. The remaining value bits are zero. Namespace 1 stores these words, owned by the same code identifier as the [sequential code words](#sequential-code-word).

The authenticated code loader must construct this bitmap once, maintaining a PUSH-immediate countdown across code words. A [taken jump](../ZoltraakEVM/ZkEvm/Circuit/Jump.lean) checks that its full 256-bit destination fits the code bounds, reads bitmap word floor(destination / 32), and extracts flag destination mod 32. There is no scan at a jump. The [efficiency review](Concrete-efficiency.md#jump-attribution) gives the full row attribution and explains the scalar-width changes.

A successful taken jump dispatches byte 0x5b, JUMPDEST, and sets PC to destination + 1. JUMPDEST's normal or pessimistic body then consumes that same byte and checks its own gas/following-byte conditions. JUMPI with a zero condition emits its actual sequentially fetched byte and does not validate the unused destination. The pessimistic components authenticate the destination and condition before reporting a target failure.

## Environment field

An environment field is a 256-bit value stored under its opcode-number key. Cold frame fields are the less frequently changed frame data kept outside execution control. Ethereum access warmth belongs to the storage/account protocol. Global fields use memory namespace 6, owned by the execution identifier. Cold frame fields use namespace 4, owned by the frame identifier. [The getter](../ZoltraakEVM/ZkEvm/Circuit/Environment.lean) checks the opcode and chooses the matching namespace and owner. It copies the authenticated value to the stack.

| Owner | Keys | Values |
|---|---|---|
| Frame | 0x30, 0x33, 0x34 | ADDRESS, CALLER, CALLVALUE |
| Frame | 0x36, 0x3d | CALLDATASIZE, RETURNDATASIZE |
| Execution | 0x32, 0x3a | ORIGIN, GASPRICE |
| Execution | 0x41–0x46 | COINBASE, TIMESTAMP, NUMBER, PREVRANDAO, GASLIMIT, CHAINID |
| Execution | 0x48, 0x4a | BASEFEE, BLOBBASEFEE |
| Execution | 0x49 | Blob count used by indexed BLOBHASH |

The entry must bind global fields to the admitted environment. Frame creation must bind frame fields to the selected call context. Frame resumption updates return-data fields. CALL and constructor frame producers bind their child fields, and the return consumers update the parent fields. [Admitted-message normalization](Concrete-admitted-message.md) binds literal environment/history facts, and [auxiliary declarations](Concrete-root-auxiliary.md) authenticate their initial records. A compressed context instead needs its commitment-opening client; unconstrained declarations do not establish that opening.

### Indexed history

BLOCKHASH reads the current block number from global field 0x43. A full 257-bit subtraction checks that current number − index lies in [1,256]. BLOBHASH reads the blob count from global field 0x49 and checks index < count without truncating the index. Invalid indices return zero.

Block and blob hashes use read-only word-valued KV namespaces 18 and 19. The owner limbs are zero, the generation is the execution identifier and the key is the full 256-bit input index. An inactive history query sends and receives the same record. The entry must authenticate the initial history values and blob count. The opcode components do not manufacture history contents.

## Calldata slice descriptor

A calldata slice descriptor is the cold frame value at key 0x100. Its four scalar limbs are source owner, byte base, byte length and source namespace. Namespace 2 identifies immutable entry calldata. Namespace 0 identifies suspended-parent RAM. The frame constructor must establish base + length < 2^64, match CALLDATASIZE to the length and keep the parent suspended while the child uses that slice. Empty slices can normalize their base to zero.

[CALLDATALOAD](../ZoltraakEVM/ZkEvm/Circuit/Calldata.lean) authenticates the input index and descriptor, then reads one or two source words when index < length. It masks bytes beyond the slice boundary. A larger 256-bit index returns zero without a buffer access. The source namespaces are restricted to 0 or 2, so the source reads cannot alias the current raw-code fetch or stack write. The descriptor is read even for an out-of-range index, preventing a witness from inventing a shorter slice.

No calldata buffer is copied solely to give the child a distinct name. The entry/frame producer and its lifetime invariant remain required parts of the complete implementation.

## Opcode coverage

Coverage counts distinct opcode bytes with concrete components, including checked families. It does not count component IDs or assert a fully linked EVM. The [declared opcode profile](../ZoltraakEVM/ZkEvm/EVM/Lowering/Table.lean) has 149 bytes; the concrete catalogue covers all 149.

| Byte range or operation | Implemented / declared | Included operations |
|---|---:|---|
| Arithmetic, 0x01–0x0b and 0x10–0x1e | 26 / 26 | MUL, DIV/MOD/SDIV/SMOD, ADDMOD/MULMOD, EXP, ADD/SUB, comparisons, bitwise, shifts, BYTE, SIGNEXTEND and CLZ |
| Environment/account/copies, 0x30–0x4a | 27 / 27 | Frame/global getters, history, calldata and external code |
| Stack/memory/control, 0x50–0x9f | 80 / 80 | PUSH/DUP/SWAP, memory, jumps, storage and MCOPY |
| STOP, RETURN, REVERT | 3 / 3 | Terminal components |
| LOG0–4 | 5 / 5 | Pooled topic-count family and shared snapshot engine |
| CALL family and SELFDESTRUCT | 5 / 5 | Shared CALL stages and inline destruction/lifecycle components |
| Other operations | 3 / 3 | [Memory Keccak](Concrete-keccak-opcode.md), [CREATE and CREATE2](Concrete-creation.md) |

No declared opcode body is missing. Warm/cold and empty/within/grow conformations are described in their respective [account](Concrete-account-opcodes.md), [storage](Concrete-storage.md), [copy](Concrete-copy-opcodes.md) and [frame-exit](Concrete-frames.md) descriptions.

## Implementation status

All 149 declared opcode bytes have concrete bodies. The
[opcode map](Concrete-opcodes.md#opcode-map) leads to the arithmetic, memory,
copy, storage, account, log, CALL/CREATE and terminal families. The
[implementation catalogue](Concrete.md#opcode-implementation-sources) links
their Lean constructors and Rust DSL dependencies.

Root admission, frame launch/return, code loading, state authentication and
public output have concrete implementations outside these local components.
The [library audit](Concrete-library-audit.md) records their integration status.
General opcode and whole-message refinement remain deferred until efficiency
review; opcode coverage alone is not a refinement theorem.
