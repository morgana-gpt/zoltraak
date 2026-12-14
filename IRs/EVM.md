# EVM message execution on IR4

An EVM message runs bytecode with a gas allowance, can invoke nested messages and ends in success, revert or fault. This page describes the Osaka implementation of one such message on [IR4](Core.md#ir4). The implementation gives both an executable function and a component network. They agree on the result and the final resource state.

## Input

An [input](../ZoltraakEVM/ZkEvm/EVM.lean#L61-L79) starts one root [frame](#frame). It supplies the block and transaction [environment](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L43-L55), the original world for SSTORE, two [journals](#journal), the root frame context, gas and an entry mode.

* In code mode the caller supplies resolved [loaded code](#loaded-code). Execution starts at byte zero.
* In precompile mode the caller supplies the precompile address. The precompile receives calldata and gas.
* In initcode mode the caller supplies the initialized account and [loaded initcode](#loaded-code). Success checks and deposits the returned code.

The caller prepares the initial warm sets, including any access list. The checkpoint precedes reversible root effects. The live journal includes any root transfer or account initialization. Transaction admission, fees, refund settlement and final deletion of marked accounts lie outside this interface. Input consistency is a caller obligation.

## Frame

A [frame](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L81-L115) is the private execution state of one message. It has an initially empty stack of at most 1024 words, zero-initialized byte memory, immutable [context](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L57-L64) and a replaceable return-data buffer. The context contains the storage owner, caller, call value, static flag, code and calldata. Each word has 256 bits. Each address has 160 bits.

The active registers are the byte position, remaining gas and memory size in words. These are passed between [deterministic units](#deterministic-unit). A suspended frame retains its registers, a continuation describing how to consume the child result and a [journal](#journal) checkpoint. The number of suspended frames is the depth. Root depth is zero. At depth 1024 the caller cannot enter another frame.

## Journal

A [journal](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L71-L79) is the part of the transaction state that a frame can roll back. It contains the current world, warm addresses, warm storage keys, transient storage, logs, the signed refund counter and the sets of created accounts and accounts marked for deletion. Each [account](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L31-L41) contains a nonce, balance, code and storage. An absent storage key reads as zero.

Warmth and stored values have separate keys. Reading an absent slot can warm it without creating a storage entry. A child revert restores the entire checkpoint. Changes already made by the caller survive that child revert.

## Loaded code

[Loaded code](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L89-L112) stores the original bytes and an immutable array indexed by byte offset. Each entry contains the byte and a flag indicating whether an instruction starts there. A proof ties the array to the bytes. The caller builds root and account code with `LoadedCode.load`. [CALL and delegation](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L26-L54) reuse the selected account’s table. [CREATE and CREATE2](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L81-L92) load fresh initcode. [Deployment](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L245) loads the returned runtime bytes separately. A suspended frame retains its own table.

The [loader](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L20-L32) visits each byte once. Its counter starts at zero. At zero it marks the byte as an instruction and sets the counter to the number of PUSH operand bytes. Otherwise it leaves the flag clear and decrements the counter. STOP and undefined opcodes leave the next byte eligible. A truncated PUSH ends at the end of the byte string.

An [instruction boundary](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L10-L18) is defined independently by starting at byte zero and advancing by one plus the PUSH width. The [lookup theorem](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L114-L128) proves that fetching 0x5b is equivalent to finding 0x5b at such a boundary. For example, in `60 5b 5b` only offset 2 is a valid destination. [Raw reads](../ZoltraakEVM/ZkEvm/EVM/Code.lean#L130-L146) preserve both occurrences and return zero beyond the end.

## Command

A [command](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L131-L161) is one request to the EVM resource [handler](Core.md#handler). The [handler](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L188-L269) maps a command and a resource state to one reply and a new resource state. Here the resource state includes the active frame, suspended frames, environment, original world and journals.

| Commands | Effect |
|---|---|
| context, depth, environment | Leave the state unchanged. Return the requested field. |
| fetch, codeSlice | Look up an opcode in [loaded code](#loaded-code), or read a range of raw bytes including PUSH operands. Fetch returns STOP outside instruction starts. |
| pop, push, dup, swap | Operate on the active stack. A missing operand or overflow gives an invalid reply and causes a frame fault. |
| read, write | Read or replace a byte range in active memory. The [deterministic unit](#deterministic-unit) charges for expansion. |
| returnData, setReturnData | Read or replace the active return-data buffer. |
| inspect, touch | Read balance, nonce, code, occupancy and previous warmth. Only touch warms the address. |
| slot, save | Read original and current values and warm the slot, or update the current value and refund. |
| tload, tstore, log | Access transient storage by owner and key, or append a log. |
| increment, initAccount, deploy | Increment the creator nonce, initialize a created account or install runtime code. |
| transfer, destroy | Transfer from the suspended caller to the target, or pay the beneficiary and mark a newly created owner for deletion. |
| enter, parent, leave | Suspend the caller and start a child, inspect the continuation, or restore the caller and commit or roll back the journal. At root, leave resolves the root checkpoint. |

## Dispatch

A [dispatch](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L61-L74) selects the next computation. It is one of three values.

* Entry reads the first opcode of a root frame running bytecode.
* Opcode carries the byte already read. The byte position points immediately past it.
* Native carries the address of a precompile.

The [hot state](../ZoltraakEVM/ZkEvm/EVM.lean#L30-L37) is a dispatch and the active [registers](#frame). It contains no pending Lean function. Reading beyond the end of code selects STOP.

## Deterministic unit

Fix [primitives](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L127-L129) for Keccak and precompiles. The optional [Osaka backend](../ZoltraakEVM/Reference/Primitives.lean#L7-L12) supplies those functions from the pinned Jaune checkout.

For each [dispatch](#dispatch) d, the [deterministic unit](../ZoltraakEVM/ZkEvm/EVM.lean#L8-L49) maps registers to a [script](Core.md#script) of [commands](#command). The script returns either the next hot state or the root result. An ordinary opcode includes the read of the next opcode. For example, a successful ADD pops two words, pushes their sum modulo 2²⁵⁶, reads the next opcode and returns its dispatch with updated registers. No separate Fetch invocation follows ADD.

A helper is a Lean definition used inside a deterministic unit. Calling a helper imposes no component boundary.

* [EXP](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L104-L134) performs repeated squaring inside the opcode. [JUMP and taken JUMPI](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L136-L150) validate the destination with [exactly one fetch](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L171-L191), including on failure. Success dispatches JUMPDEST directly. Untaken JUMPI only fetches the next opcode. JUMPDEST still executes and charges gas.
* [Data operations](../ZoltraakEVM/ZkEvm/EVM/Data.lean#L6-L119) handle environmental queries, external accounts, copying, memory, hashing, logs and storage. MCOPY reads the source before writing. SSTORE uses original, current and proposed values, with a separate cold surcharge.
* [CALL](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L15-L68) includes preparation, delegation resolution, gas forwarding and entry. Success dispatches the first child opcode or a precompile. A depth or balance failure pushes zero and dispatches the next caller opcode. CALLCODE retains the owner. DELEGATECALL also retains the caller and value. STATICCALL sets the inherited static flag.
* [CREATE](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L70-L114) includes initcode metering, address derivation, collision checking and child initialization. The creator nonce increment and target warming precede the child checkpoint.
* [Frame completion](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L116-L158) reads the parent once, checks any code deposit, resolves the checkpoint and restores the caller or returns the root result. REVERT preserves output bytes and unused gas. Fault returns neither. A call copies at most the requested output length. Successful nested creation pushes the address and clears return data.

## Reference visit

One reference [visit](Core.md#component-and-visit) checks one complete [deterministic unit](#deterministic-unit). Its [row](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L17-L38) contains an index i, incoming hot state, outgoing hot state or result, and the ordered list of command and reply pairs. The local condition requires that those replies lead the script to exactly that output.

The [table](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L114-L127) reserves tag 0 for the boundary. The [driver](../ZoltraakEVM/ZkEvm/EVM.lean#L51-L59) assigns tags 1 through 256 to opcode byte plus one, 257 to entry and 258 to native execution. Undefined bytes fault.

The boundary consumes the claim, sends the initial private ticket and receives the final ticket. It emits one endpoint [packet](Core.md#packet). Each other visit consumes a ticket at i, emits a packet containing its complete ordered list at i and sends a ticket at i + 1. A disconnected nonempty set of balanced visits would have a least input index with no preceding output. The [protocol](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L184-L199) replays the lists in ticket order and every command within each list in order.

## Split lowering

For each [dispatch](#dispatch), supply a [function witness](Core.md#function-witness) for the entire [deterministic unit](#deterministic-unit). Its network may check an invocation in one visit or split the work across multiple visits, including different conformations or loop iterations. The proof must account for every possible ordered interaction history. There is no obligation to supply witnesses for the internal helpers.

A [split step](../ZoltraakEVM/ZkEvm/EVM.lean#L97-L108) invokes the selected witness with the incoming registers and resource state. Its output and final resource state become the next step's input. The [split theorem](../ZoltraakEVM/ZkEvm/EVM.lean#L159-L165) proves that the reference network accepts exactly when some finite sequence of these invocations reaches the same root result and final resource state. This theorem assumes a family of witnesses. Building optimized witnesses and laying out their networks in one physical table remain separate tasks.

## Acceptance

For [input](#input) x, result r and final resource state s, [accepts_iff](../ZoltraakEVM/ZkEvm/EVM.lean#L81-L89) proves that IR4 accepts (x, r, s) exactly when some finite budget makes run return (r, s). Each budget unit pays for one [deterministic unit](#deterministic-unit), including entry when used. Exhausting this budget is inconclusive. EVM gas exhaustion instead produces a fault. [Determinism](../ZoltraakEVM/ZkEvm/EVM.lean#L91-L95) gives uniqueness of r and s.

The [driver theorems](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L250-L279) concern the reference implementation. Equivalence to another EVM specification remains open. Byte ranges and entire transcripts are semantic values. Reference visit counts alone do not measure physical RCS cost.
