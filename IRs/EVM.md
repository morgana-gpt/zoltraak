# EVM message execution on IR4

An EVM message runs bytecode with a gas allowance, can invoke nested messages and ends in success, revert or fault. This page describes execution of one Osaka message on [IR4](Core.md#ir4). The intended unit of lowering is [one opcode through dispatch](#deterministic-unit). The [public claim](#public-claim) uses two roots. The executable model keeps the corresponding resource state privately.

## Input

An [input](../ZoltraakEVM/ZkEvm/EVM.lean#L62-L85) starts one root [frame](#frame). It supplies the block and transaction [environment](../ZoltraakEVM/ZkEvm/EVM/State.lean#L75-L87), original world for SSTORE, two [journals](#journal), the root frame context, gas, a [code pool](#code-pool), calldata and an entry mode.

* In code mode the context selects the resolved code identifier. Execution starts at byte zero.
* In precompile mode the caller supplies the precompile address. The precompile receives a [view](#view) of calldata and a gas budget.
* In initcode mode the caller supplies the initialized account and initcode. Success checks and deposits the returned code.

The caller prepares the initial warm sets, including any access list. The root checkpoint precedes reversible root effects. The live journal includes any root transfer or account initialization. Transaction admission, fees, refund settlement and deletion of marked accounts lie outside this interface.

## Frame

A [frame](../ZoltraakEVM/ZkEvm/EVM/State.lean#L184-L209) belongs to one message. It contains a [context](../ZoltraakEVM/ZkEvm/EVM/State.lean#L89-L95), the active [loaded code](#loaded-code), a stack of at most 1024 words, zero-initialized [memory](#memory), and calldata and return-data [views](#view). The context supplies the storage owner, caller, call value, static flag and account code identifier. A creation frame executes its own temporary initcode.

The active registers are the byte position, remaining gas and memory size in words. A suspended frame retains its registers, a continuation and an [undo mark](#undo-mark). Stack height and call depth are array sizes. The last stack entry is the top. Root depth is zero. At depth 1024 the caller cannot enter another frame.

## Memory

[Memory](../ZoltraakEVM/ZkEvm/EVM/Memory.lean#L16-L45) maps aligned word indices to 256-bit big-endian words. For byte offset p the first index is ⌊p/32⌋. A 32-byte read or write touches one cell when p is aligned and at most two otherwise. Partial writes preserve all other bytes. The executable backing is a persistent tree. These counts refer to logical cells, independent of the cost of a tree operation.

## View

A [view](../ZoltraakEVM/ZkEvm/EVM/Memory.lean#L47-L82) is an immutable backing, byte offset and length. The backing can be a memory version, an indexed byte array or [loaded code](#loaded-code). A read beyond the end yields zeros. [Freezing memory](../ZoltraakEVM/ZkEvm/EVM/Memory.lean#L88-L100) retains its current version. Later writes leave the view unchanged.

A [source](../ZoltraakEVM/ZkEvm/EVM/State.lean#L97-L111) in a command names a range of active memory, calldata, return data, active code, account code by identifier or the empty view. The [resource manager](../ZoltraakEVM/ZkEvm/EVM/State.lean#L216-L234) resolves sources privately. No backing crosses an opcode port.

* [CALL entry](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L108-L121) freezes the input range after checking balance and depth. Rejected calls still pay for memory expansion but never read the input range.
* [Frame exit](../ZoltraakEVM/ZkEvm/EVM/State.lean#L250-L268) captures output before restoring the parent. Its return-data view keeps the child memory version alive even on REVERT. Only min(requested size, output size) bytes are copied to parent memory.
* A view lives while a frame, log or output retains it. Clearing return data, leaving a frame or undoing a log drops that reference. An empty range retains no memory root.
* MCOPY reads the original version throughout the copy. Copying n bytes takes ⌈n/32⌉ iterations, including the final masked write. RETURNDATACOPY checks the complete source interval even at zero size.

## Journal

The [journal](../ZoltraakEVM/ZkEvm/EVM/State.lean#L113-L128) contains the world, warm addresses, warm storage keys, transient storage, logs, signed refund counter and sets of created accounts and accounts marked for deletion. An [account](../ZoltraakEVM/ZkEvm/EVM/State.lean#L46-L55) stores its nonce, balance, code identifier and storage. Absent slots read as zero. Warmth is independent of presence. SLOAD reads only current storage and warmth. SSTORE also reads original storage.

### Undo mark

An [undo mark](../ZoltraakEVM/ZkEvm/EVM/State.lean#L130-L182) is the number of live undo records at child entry. Nested updates record the previous account with its persistent storage root, previous transient value, refund delta, log append or newly inserted set member. An already warm key needs no warmth record.

Child revert consumes records in reverse order down to the mark. Child success leaves the records available to an enclosing revert. Returning to root discards the nested trail. The root itself can revert to its supplied checkpoint. The [rewind theorems](../ZoltraakEVM/ZkEvm/EVM/State.lean#L164-L182) show how one inverse operation is applied and how many records remain. A mark at m with current count n takes n − m inverse operations. The implementation uses a single trail for all suspended frames.

## Loaded code

[Loaded code](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L89-L112) stores the original bytes and an immutable array indexed by byte offset. Each entry contains the byte and a flag indicating whether an instruction starts there. A proof ties the array to the bytes.

The [loader](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L20-L32) visits each byte once. Its counter starts at zero. At zero it marks the byte as an instruction and sets the counter to the number of PUSH operand bytes. Otherwise it leaves the flag clear and decrements the counter. STOP and undefined opcodes leave the next byte eligible. A truncated PUSH ends at the end of the byte string.

An [instruction boundary](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L10-L18) is defined independently by starting at byte zero and advancing by one plus the PUSH width. The [lookup theorem](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L114-L128) proves that fetching 0x5b is equivalent to finding 0x5b at such a boundary. For example, in `60 5b 5b` only offset 2 is a valid destination. [Raw reads](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L130-L146) preserve both occurrences and return zero beyond the end.

## Code pool

A [code pool](../ZoltraakEVM/ZkEvm/EVM/State.lean#L10-L44) gives each distinct stored byte string a local identifier. Start with `CodeBook.init crypto` and thread the pool returned by `book.intern crypto bytes` through account construction. Zero denotes the empty image. A new image gets its [instruction index](#loaded-code), Keccak digest and delegation target once. The reverse lookup compares actual bytes. [Cache validity](../ZoltraakEVM/ZkEvm/EVM/Endpoints.lean#L10-L78) is proved for initialization and insertion.

[Account metadata](../ZoltraakEVM/ZkEvm/EVM/State.lean#L57-L73) includes the identifier, length, digest, delegation target, balance, nonce, warmth and occupancy flags. EXTCODEHASH reads the digest, returning zero for a dead account. CALL and delegation select a stored image by identifier. CREATE runs a temporary image local to its frame. CREATE2 hashes the initcode for address derivation. Successful deposit interns the returned runtime bytes. Reverting the account change removes the association. Cached immutable images may be reused later.

## Command

A [command](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L16-L50) is one request to the resource [handler](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L123-L196). Its reply type depends on the command. A proposed transcript cannot supply a byte sequence as the reply to a stack pop. An operation with no returned data has reply type Unit.

| Commands | Effect and reply |
|---|---|
| context, depth, environment | Return context, depth in 0…1024 or the requested environmental word. |
| fetch, immediate | Read an opcode byte or a zero-padded PUSH operand of at most 32 bytes. |
| pop, push, dup, swap | Pop returns an optional word. The others return a success bit. Failure faults the frame. |
| size, read, write, copy | Read a length or word, write one byte or word, or copy a range from a [source](#view). |
| clearReturnData | Drop the previous return-data view. |
| inspect, touch | Return [account metadata](#code-pool). Touch also warms the address. |
| sload, slot, save | Read and warm a slot, optionally obtain its original value, or update storage and refund. |
| tload, tstore, log | Read or update transient storage, or append topics and a frozen memory range. |
| hash, native | Hash a range or run a precompile on calldata. Native output stays in the frame. The reply gives cost and length on success. |
| increment, initAccount, loadCode, deploy | Increment the creator nonce, initialize an account, intern runtime bytes or assign the resulting identifier. |
| transfer, destroy | Transfer from the caller or pay the beneficiary and mark a newly created owner for deletion. |
| enter, parent, leave | Enter a child, inspect the saved continuation or resolve a frame and retain its output. |

## Dispatch

A [dispatch](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L60-L71) selects the next computation. It is one of three values.

* Entry reads the first opcode of a root frame running bytecode.
* Opcode carries the byte already read. The byte position points immediately past it.
* Native carries the address of a precompile.

The [hot state](../ZoltraakEVM/ZkEvm/EVM.lean#L31-L38) is a dispatch and the active [registers](#frame). It contains no pending Lean function. Reading beyond the end of code selects STOP.

## Deterministic unit

Fix [primitives](../ZoltraakEVM/ZkEvm/EVM/State.lean#L6-L8) for Keccak and precompiles. The optional [Osaka backend](../ZoltraakEVM/Reference/Primitives.lean#L7-L48) uses the pinned Jaune checkout for cryptography. Identity retains the input view. Fixed-width precompiles bound their input before converting a view to bytes.

For each [dispatch](#dispatch) d, the [deterministic unit](../ZoltraakEVM/ZkEvm/EVM.lean#L8-L50) maps registers to a [script](Core.md#script) of [commands](#command). The script returns either the next hot state or the root result. An ordinary opcode includes the read of the next opcode. For example, a successful ADD pops two words, pushes their sum modulo 2²⁵⁶, reads the next opcode and returns its dispatch with updated registers. No separate Fetch invocation follows ADD.

A helper is a Lean definition used inside a deterministic unit. Calling a helper imposes no component boundary.

* [EXP](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L104-L134) performs repeated squaring inside the opcode. [JUMP and taken JUMPI](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L135-L149) validate the destination with [exactly one fetch](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L175-L195), including on failure. Success dispatches JUMPDEST directly. Untaken JUMPI only fetches the next opcode. JUMPDEST still executes and charges gas.
* [Data operations](../ZoltraakEVM/ZkEvm/EVM/Data.lean#L6-L125) handle environmental queries, external accounts, copying, memory, hashing, logs and storage. MCOPY reads the source before writing. SSTORE uses original, current and proposed values, with a separate cold surcharge.
* [CALL](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L15-L65) includes preparation, delegation resolution, gas forwarding and entry. Success dispatches the first child opcode or a precompile. A depth or balance failure pushes zero and dispatches the next caller opcode. CALLCODE retains the owner. DELEGATECALL also retains the caller and value. STATICCALL sets the inherited static flag.
* [CREATE](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L67-L116) includes initcode metering, address derivation, collision checking and child initialization. The creator nonce increment and target warming precede the child checkpoint.
* [Frame completion](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L118-L164) reads the parent once, checks any code deposit, resolves the checkpoint and restores the caller or returns the root result. REVERT preserves output bytes and unused gas. Fault returns neither. A call copies at most the requested output length. Successful nested creation pushes the address and clears return data.

## Reference visit

One reference [visit](Core.md#component-and-visit) checks one complete [deterministic unit](#deterministic-unit). Its [row](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L17-L38) contains an index i, incoming hot state, outgoing hot state or result, and the ordered list of command and reply pairs. The local condition requires that those replies lead the script to exactly that output.

The [table](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L114-L127) reserves tag 0 for the boundary. The [driver](../ZoltraakEVM/ZkEvm/EVM.lean#L52-L60) assigns tags 1 through 256 to opcode byte plus one, 257 to entry and 258 to native execution. Undefined bytes fault.

The boundary consumes the claim, sends the initial private ticket and receives the final ticket. It emits one endpoint [packet](Core.md#packet). Each other visit consumes a ticket at i, emits a packet containing its complete ordered list at i and sends a ticket at i + 1. A disconnected nonempty set of balanced visits would have a least input index with no preceding output. The [protocol](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L184-L199) replays the lists in ticket order and every command within each list in order.

## Split lowering

For each [dispatch](#dispatch), supply a [function witness](Core.md#function-witness) for the entire [deterministic unit](#deterministic-unit). Its network may check an invocation in one visit or split the work across multiple visits, including different conformations or loop iterations. The proof must account for every possible ordered interaction history. There is no obligation to supply witnesses for the internal helpers.

A [split step](../ZoltraakEVM/ZkEvm/EVM.lean#L103-L129) invokes the selected witness with the incoming registers. The witness carries Unit in both state fields. The resource protocol checks its numbered command history against the private state. The output selects the next dispatch or ends execution. The [split theorem](../ZoltraakEVM/ZkEvm/EVM.lean#L170-L176) proves that the reference network accepts exactly when some finite sequence of these invocations reaches the same root result and final resource state. The [shared recovery lowering](EVM-lowering.md) proves the same step relation using fixed-width clients and one recovery component. Linking the networks in one physical table remains a separate task.

## Acceptance

For [input](#input) x, result r and final resource state s, [accepts_iff](../ZoltraakEVM/ZkEvm/EVM.lean#L87-L95) proves that IR4 accepts (x, r, s) exactly when some finite budget makes run return (r, s). Each budget unit pays for one [deterministic unit](#deterministic-unit), including entry when used. Exhausting this budget is inconclusive. EVM gas exhaustion instead produces a fault. [Determinism](../ZoltraakEVM/ZkEvm/EVM.lean#L97-L101) gives uniqueness of r and s.

The [driver theorems](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L250-L279) describe the private executable model. Equivalence to another EVM specification remains open.

## Public claim

A [public claim](../ZoltraakEVM/ZkEvm/EVM/Endpoints.lean#L88-L115) consists of the entry hot state, result, input root and output root. Each root is one 256-bit word. The [result](../ZoltraakEVM/ZkEvm/EVM/State.lean#L270-L278) gives status, remaining gas and output length. The actual bytes are accessible through the final frame’s return-data [view](#view).

An endpoint scheme supplies an opening relation for the initialized message and an output commitment function. An opening must establish [valid code references](../ZoltraakEVM/ZkEvm/EVM/Endpoints.lean#L80-L94). Two openings of the same input root must determine the same input or exhibit a Keccak collision among their evidence. The output function should bind the observable journal effects and returned bytes. The [acceptance theorem](../ZoltraakEVM/ZkEvm/EVM/Endpoints.lean#L117-L138) relates these compact claims to private execution. [Collision or determinism](../ZoltraakEVM/ZkEvm/EVM/Endpoints.lean#L140-L156) proves agreement on result and output root under that input binding hypothesis.

The [authenticated scalar lowering](Roots.md) implements openings and computes the final state root from the changed declarations. Its [agreement theorem](Roots.md#proof-of-determinism) allows different private catalogues. The older endpoint scheme here still expects a binding for the entire initialized message.

## Cost model

| Operation | Work exposed at this level |
|---|---|
| Successful ADD | Two pops, one push and one opcode fetch |
| Jump validation | One indexed fetch |
| EXTCODEHASH | One account touch with cached digest |
| CALL input and frame return | One view descriptor each, independent of length |
| MLOAD, MSTORE, MSTORE8 | At most two aligned memory cells each |
| Range copy | One source window and one masked write per 32 bytes or fraction |
| Child checkpoint | One undo mark |
| Child rollback | One inverse operation per retained record since entry |

These are logical access counts. Authentication, cryptographic backends, code indexing and actual copied bytes still require work. Physical RCS costs depend on the chosen witnesses, field widths and layout. Gas, lengths and identifiers use natural numbers in the semantic model. A concrete encoding must establish suitable bounds.

## ADD lowering

This specialized witness separates successful ADD from every fault. The current [shared recovery lowering](EVM-lowering.md#conformation) uses two ADD tags and delegates frame unwinding to the shared component.

The [ADD witness](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L221-L232) implements a complete [deterministic unit](#deterministic-unit) using the fixed-width [choice rule](../ZoltraakEVM/ZkEvm/Lowering/Choice.lean#L60-L88). Its six local tags are alternatives for one invocation. [Every accepted invocation uses exactly one client visit](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L234-L246). Each visit consumes one claim and produces the listed number of resource packets plus one trailer. The resource implementation and the field encoding of 256-bit addition have separate costs.

| Local tag | Resource packets | Accepted path |
|---|---:|---|
| 0 | 4 | Successful ADD and fetch |
| 1 | 3 | First pop fails at root |
| 2 | 4 | Second pop fails or gas is insufficient at root |
| 3 | 5 | First pop fails in a child, or the sum push fails at root |
| 4 | 6 | Second pop fails or gas is insufficient in a child |
| 5 | 7 | Sum push fails in a child |

The [success relation](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L136-L147) checks two successful pops, at least three gas, a successful push of the sum modulo 2²⁵⁶ and the next opcode fetch. It advances the byte position by one, subtracts three gas and preserves the memory size.

A [failed attempt](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L126-L134) is followed by a [frame exit](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L95-L101). A root fault inspects the parent and leaves the frame. A child fault also pushes zero and fetches the next caller opcode. A rejected push during that recovery rejects the transcript. The local contract must handle a failed sum push even though two successful pops guarantee space in a valid stack. This accounts for tag 5.

The [script equality](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L62-L90) connects the opcode to an explicit decision tree. [Soundness](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L160-L183) checks each row against that tree. [Coverage](../ZoltraakEVM/ZkEvm/EVM/Lowering/Add.lean#L193-L219) assigns every completed transcript a row.
