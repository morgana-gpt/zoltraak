# EVM message execution on IR4

An EVM message runs bytecode with a gas allowance, can invoke nested messages and ends in success, revert or fault. This page describes the Osaka implementation of one such message on [IR4](Core.md#ir4). The implementation gives both an executable function and a component network. They agree on the result and the final resource state.

## Input

An [input](../ZoltraakEVM/ZkEvm/EVM.lean#L85-L103) starts one root [frame](#frame). It supplies the block and transaction [environment](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L43-L55), the original world for SSTORE, two [journals](#journal), the root frame context, gas and an entry mode.

* In code mode the caller supplies resolved bytecode. Execution starts at byte zero.
* In precompile mode the caller supplies the precompile address. The precompile receives calldata and gas.
* In initcode mode the caller supplies the initialized account and initcode. Success checks and deposits the returned code.

The caller prepares the initial warm sets, including any access list. The checkpoint precedes reversible root effects. The live journal includes any root transfer or account initialization. Transaction admission, fees, refund settlement and final deletion of marked accounts lie outside this interface. Input consistency is a caller obligation.

## Frame

A [frame](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L81-L115) is the private execution state of one message. It has an initially empty stack of at most 1024 words, zero-initialized byte memory, immutable [context](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L57-L64) and a replaceable return-data buffer. The context contains the storage owner, caller, call value, static flag, code and calldata. Each word has 256 bits. Each address has 160 bits.

The active registers are the byte position, remaining gas and memory size in words. These are passed between [phases](#phase). A suspended frame retains its registers, a continuation describing how to consume the child result and a [journal](#journal) checkpoint. The number of suspended frames is the depth. Root depth is zero. At depth 1024 the caller cannot enter another frame.

## Journal

A [journal](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L71-L79) is the part of the transaction state that a frame can roll back. It contains the current world, warm addresses, warm storage keys, transient storage, logs, the signed refund counter and the sets of created accounts and accounts marked for deletion. Each [account](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L31-L41) contains a nonce, balance, code and storage. An absent storage key reads as zero.

Warmth and stored values have separate keys. Reading an absent slot can warm it without creating a storage entry. A child revert restores the entire checkpoint. Changes already made by the caller survive that child revert.

## Command

A [command](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L131-L159) is one request to the EVM resource [handler](Core.md#handler). The [handler](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L186-L266) maps a command and a resource state to one reply and a new resource state. Here the resource state includes the active frame, suspended frames, environment, original world and journals.

| Commands | Effect |
|---|---|
| idle, context, depth, environment | Leave the state unchanged. Return the requested field or an empty reply. |
| pop, push, dup, swap | Operate on the active stack. A missing operand or overflow gives an invalid reply and causes a frame fault. |
| read, write | Read or replace a byte range in active memory. The [phase](#phase) charges for expansion. |
| returnData, setReturnData | Read or replace the active return-data buffer. |
| inspect, touch | Read balance, nonce, code, occupancy and previous warmth. Only touch warms the address. |
| slot, save | Read original and current values and warm the slot, or update the current value and refund. |
| tload, tstore, log | Access transient storage by owner and key, or append a log. |
| increment, initAccount, deploy | Increment the creator nonce, initialize a created account or install runtime code. |
| transfer, destroy | Transfer from the suspended caller to the target, or pay the beneficiary and mark a newly created owner for deletion. |
| enter, parent, leave | Suspend the caller and start a child, inspect the continuation, or restore the caller and commit or roll back the journal. At root, leave resolves the root checkpoint. |

## Phase

A [phase](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L47-L73) names one deterministic computation. Its [body](../ZoltraakEVM/ZkEvm/EVM.lean#L8-L42) takes the registers and builds a [script](Core.md#script) of [commands](#command). The script returns the next phase and registers or signals a fault. Fetch reads one opcode, using STOP beyond the code, and increments the byte position. An opcode can finish in one phase or select a helper phase.

* [Arithmetic and control](../ZoltraakEVM/ZkEvm/EVM/Steps.lean#L77-L175) include a power phase consuming one exponent bit and a jump phase scanning one instruction boundary. The scan skips PUSH payloads.
* [Data operations](../ZoltraakEVM/ZkEvm/EVM/Data.lean#L6-L119) handle environmental queries, external accounts, byte copying, memory, hashing, logs and persistent and transient storage. MCOPY reads the source before writing. SSTORE uses original, current and proposed values, with a separate cold surcharge.
* [CALL preparation](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L15-L72) obtains operands and expands memory. Resolve warms the target and follows at most one delegation. Invoke limits forwarded gas, checks depth and balance, selects the child context and enters the child before transferring value. CALLCODE retains the owner. DELEGATECALL also retains the caller and value. STATICCALL sets the inherited static flag. Write-sensitive operations test that flag directly.
* [CREATE preparation](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L74-L118) meters initcode. Create computes the address from the creator and nonce or the CREATE2 salt and initcode hash. Launch checks occupancy and enters the child. The creator nonce increment and target warming precede the child checkpoint.
* [Exit and resume](../ZoltraakEVM/ZkEvm/EVM/Frames.lean#L130-L158) check code deposit, resolve the checkpoint and return unused gas. REVERT preserves the output bytes and unused gas. Fault returns neither. A call copies at most the requested output length. Successful nested creation pushes the address and clears return data.

## Visit

An EVM [visit](Core.md#component-and-visit) handles one pending request or a phase transition. The [hot state](../ZoltraakEVM/ZkEvm/EVM.lean#L44-L83) consists of a phase tag and the pending script, including its captured registers and operands. A request advances the script with the reply. A phase transition emits idle and starts the next script or returns the result.

The [table](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L113-L126) reserves tag 0 for the boundary, tags 1 through 256 for opcode byte plus one, and tags 257 through 267 for helper phases. Undefined bytes fault. The halt phase is consumed by the preceding transition, so its reserved tag needs no ordinary visit. These are semantic tags. No physical component ID allocation or conformation count follows from them.

The boundary consumes the claim, sends the initial private ticket and receives the final ticket. It emits one endpoint [packet](Core.md#packet). Each other visit consumes a ticket (i, hot state), emits a command and reply at i and sends a ticket at i + 1. Thus a phase issuing k commands takes k + 1 visits. The ticket order forces one execution even though the witness lists visits in arbitrary order. A disconnected nonempty set of balanced visits would have a least input index with no preceding output.

## Acceptance

Fix [primitives](../ZoltraakEVM/ZkEvm/EVM/Resources.lean#L127-L129) for Keccak and precompiles. The optional [Osaka backend](../ZoltraakEVM/Reference/Primitives.lean#L7-L12) supplies those functions from the pinned Jaune checkout. The EVM implementation supplies the instruction and frame semantics.

For [input](#input) x, result r and final resource state s, [accepts_iff](../ZoltraakEVM/ZkEvm/EVM.lean#L105-L113) proves that IR4 accepts (x, r, s) exactly when some finite visit budget makes run return (r, s). Running out of this budget is inconclusive. EVM gas exhaustion instead produces a fault. [Determinism](../ZoltraakEVM/ZkEvm/EVM.lean#L115-L119) gives uniqueness of r and s. Both follow from the [driver theorems](../ZoltraakEVM/ZkEvm/Lowering/Driver.lean#L241-L271).

These results concern this implementation. Equivalence to another EVM specification remains open. The pending script can contain Lean functions, and byte ranges and cryptographic operations are semantic values and operations. A later lowering must choose finite encodings and supply [component and resource witnesses](Core.md). Visit counts alone do not measure the cost of those operations.
