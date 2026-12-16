# Concrete stack, control and environment workers

This part of the [component catalogue](Concrete.md) consists of fixed Boolean circuits with explicit permutation ports. It implements individual opcode transitions. The [execution control](Concrete-resources.md#execution-control) tuple supplies PC, gas, stack height, frame/code identifiers and the paid memory extent. The entry, frame manager and authenticated code loader must establish the initial resources. [Root setup](Concrete-root-admission.md), [root entry](Concrete-root-call-entry.md), [settlement](Concrete-root-settlement.md) and [auxiliary declarations](Concrete-root-auxiliary.md) provide those enclosing interfaces.

## Opcode family

An opcode family is one parameterized operation implemented by a physical backend component. Its input dispatch label is the literal opcode byte. The component constrains its family membership and derives its parameter from that byte. A physical component can therefore consume several logical dispatch bytes without interpreting arbitrary EVM instructions. Every valid conformation for a given opcode consumes the same byte; the witness chooses which physical matrix handles the message.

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

The measured normal rows are 915 for DUP, 992 for SWAP, 2,723 for the one-word PUSH path, 6,528 for generic PUSH, 683 for JUMP, 1,472 for JUMPI and 990 for the environment getter family. Pooling PUSH widths reduces physical IDs and introduces a variable-width shifter; this is an explicit cost tradeoff for review.

These additions use 25 physical components for 91 opcode bytes. Together with the arithmetic, memory/hash, copy, storage, account, call, creation and terminal bodies, the catalogue has bodies for all149 declared opcode bytes in its declared EVM profile. This is coverage of concrete bodies, not a completed EVM refinement proof.

## Stack depth

Stack depth counts from one at the current top. If the height is h, DUP at depth d reads key h − d and writes the copied value to key h. It requires 1 ≤ d ≤ h < 1024 and increases the height by one. SWAP at depth d exchanges keys h − 1 and h − 1 − d. It requires 1 ≤ d < h ≤ 1024 and preserves the height. The [DUP/SWAP workers](../ZoltraakEVM/ZkEvm/Circuit/Stack.lean) derive d from four checked dispatch bits. Their data movements are affine wiring.

POP requires h ≥ 1 and decreases the height without reading the discarded value. The backing stack word remains available for the frame's closing declaration. A later push overwrites it through the ordinary memory history. The hot getter worker pushes the current code size, opcode PC, 32 times the paid memory word count, post-charge remaining gas, or zero. It does not read cold context for those values.

## Sequential code word

A sequential code word contains 32 original code bytes in big-endian byte order. It uses namespace 5 of the [memory history](Concrete-resources.md#memory-history), owned by the code identifier. Sequential opcode fetches now read this namespace directly. Instruction-start correctness is an invariant established by entry dispatch, immediate widths and validated jumps.

### PUSH immediate

The immediate width k is one plus the low five bits of the checked PUSH opcode. Let p be the input PC, which points just after that opcode. The result is the next k bytes interpreted as a big-endian integer, with missing bytes replaced by zero. The next opcode is fetched at p + k and outgoing PC is p + k + 1.

The [one-word PUSH worker](../ZoltraakEVM/ZkEvm/Circuit/Push.lean) requires both the immediate and the following opcode to lie in the same existing code word. It combines one variable shift with a checked low-byte mask. It uses one code interaction and one stack write.

The generic PUSH worker reads at most two neighboring code words. It masks the immediate to min(k, max(0, code size − p)) bytes before placing those bytes in the result. It selects the next opcode from those same words. Reads beyond the declared code size cancel identical record pairs. This implements truncated PUSH and EOF without trusting padding bytes in a partial code word. The pessimistic worker has the same bounded data path and enters shared fault only for a real stack/gas failure or an undefined next opcode.

## Jump-destination bitmap

A jump-destination bitmap word stores 32 flags in its low 32 bits. Flag j says that code byte 32i + j is an instruction-start JUMPDEST. The remaining value bits are zero. Namespace 1 stores these words, owned by the same code identifier as the [sequential code words](#sequential-code-word).

The authenticated code loader must construct this bitmap once, maintaining a PUSH-immediate countdown across code words. A [taken jump](../ZoltraakEVM/ZkEvm/Circuit/Jump.lean) checks that its full 256-bit destination fits the code bounds, reads bitmap word floor(destination / 32), and extracts flag destination mod 32. There is no scan at a jump. The [efficiency review](Concrete-efficiency.md#jump-attribution) gives the full row attribution and explains the scalar-width changes.

A successful taken jump dispatches byte 0x5b, JUMPDEST, and sets PC to destination + 1. JUMPDEST's normal or pessimistic body then consumes that same byte and checks its own gas/following-byte conditions. JUMPI with a zero condition emits its actual sequentially fetched byte and does not validate the unused destination. The pessimistic workers authenticate the destination and condition before reporting a target failure.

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

Block and blob hashes use read-only word-valued KV namespaces 18 and 19. The owner limbs are zero, the generation is the execution identifier and the key is the full 256-bit input index. An inactive history query sends and receives the same record. The entry must authenticate the initial history values and blob count. The opcode workers do not manufacture history contents.

## Calldata slice descriptor

A calldata slice descriptor is the cold frame value at key 0x100. Its four scalar limbs are source owner, byte base, byte length and source namespace. Namespace 2 identifies immutable entry calldata. Namespace 0 identifies suspended-parent RAM. The frame constructor must establish base + length < 2^64, match CALLDATASIZE to the length and keep the parent suspended while the child uses that slice. Empty slices can normalize their base to zero.

[CALLDATALOAD](../ZoltraakEVM/ZkEvm/Circuit/Calldata.lean) authenticates the input index and descriptor, then reads one or two source words when index < length. It masks bytes beyond the slice boundary. A larger 256-bit index returns zero without a buffer access. The source namespaces are restricted to 0 or 2, so the source reads cannot alias the current raw-code fetch or stack write. The descriptor is read even for an out-of-range index, preventing a witness from inventing a shorter slice.

No calldata buffer is copied solely to give the child a distinct name. The entry/frame producer and its lifetime invariant remain required parts of the complete implementation.

## Opcode coverage

Coverage counts distinct opcode bytes with concrete workers, including checked families. It does not count component IDs or assert a fully linked EVM. The [declared opcode profile](../ZoltraakEVM/ZkEvm/EVM/Lowering/Table.lean) has 149 bytes; the concrete catalogue covers all149.

| Byte range or operation | Implemented / declared | Included operations |
|---|---:|---|
| Arithmetic, 0x01–0x0b and 0x10–0x1e | 26 / 26 | MUL, DIV/MOD/SDIV/SMOD, ADDMOD/MULMOD, EXP, ADD/SUB, comparisons, bitwise, shifts, BYTE, SIGNEXTEND and CLZ |
| Environment/account/copies, 0x30–0x4a | 27 / 27 | Frame/global getters, history, calldata and external code |
| Stack/memory/control, 0x50–0x9f | 80 / 80 | PUSH/DUP/SWAP, memory, jumps, storage and MCOPY |
| STOP, RETURN, REVERT | 3 / 3 | Terminal workers |
| LOG0–4 | 5 / 5 | Pooled topic-count family and shared snapshot engine |
| CALL family and SELFDESTRUCT | 5 / 5 | Shared CALL stages and inline destruction/lifecycle workers |
| Other operations | 3 / 3 | [Memory Keccak](Concrete-keccak-opcode.md), [CREATE and CREATE2](Concrete-creation.md) |

No declared opcode body is missing. Warm/cold and empty/within/grow conformations are described in their respective [account](Concrete-account-opcodes.md), [storage](Concrete-storage.md), [copy](Concrete-copy-opcodes.md) and [frame-exit](Concrete-frames.md) descriptions.

## Remaining opcode bodies

| Area | Opcode bytes |
|---|---|
| Declared ordinary bytes | None missing |

[EXP](Concrete-exponentiation.md) now has direct fast cases and a ranked private arithmetic job, with a maintained witness coordinator. Its worst-case product cost remains under backend review. [ADDMOD/MULMOD](Concrete-modular-opcodes.md) now have concrete bodies and exact pure helpers. [Division/remainder](Concrete-division-opcodes.md) is connected, including narrow and zero-divisor paths; its wide multiplication backend remains under efficiency review. Only precompiles involving bigint multiplication are excluded. Root CALL/CREATE, code loading/manifests, paired trie traversal, literal context declarations and public root/output gates are implemented. [Complete message compositions](Concrete-root-auxiliary.md#definition-7-complete-bytecode-and-storage-composition) exercise those interfaces; general EVM refinement remains open.

The catalogue includes [CREATE/CREATE2 preparation](Concrete-creation.md), [creator nonce admission](Concrete-creation-entry.md), [source-bound code/address resolution](Concrete-creation-code.md), [target initialization and constructor launch](Concrete-creation-launch.md), and [rollback/deployment/return](Concrete-creation-return.md). Actual complete empty-CREATE and six-opcode constructor-CREATE2 traces close their resource boundaries. These are executable body checks, not root authentication or refinement proofs. The [identity child driver](Concrete-identity.md) is implemented at the existing native-control/frame-halt interface; literal root input/output binding is implemented through [admitted contexts](Concrete-admitted-message.md) and [public output](Concrete-root-public.md).

The [SHA-256/RIPEMD-160 child drivers](Concrete-hash-precompiles.md) and
[BLAKE2F driver](Concrete-blake2f.md) complete the allowed child precompile
bodies alongside identity. Their native-control address and frame-halt
interfaces are shared with CALL; they add no ordinary EVM opcode bytes.

[Root hash admission](Concrete-root-hash-precompiles.md) and
[root result/identity transport](Concrete-root-native.md) supply the native
root wrappers. [Root setup](Concrete-root-admission.md),
[literal context declarations](Concrete-root-auxiliary.md),
[account traversal](Concrete-trie-account-traversal.md) and
[public output](Concrete-root-public.md) supply their enclosing message boundary.
