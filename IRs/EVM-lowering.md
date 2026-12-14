# Lowering EVM deterministic units to IR4

A [deterministic unit](EVM.md#deterministic-unit) executes one opcode through the next dispatch or the end of the message. Entry and native execution are also deterministic units. We give each [dispatch](EVM.md#dispatch) a [function witness](Core.md#function-witness) with one [IR4 visit](Core.md#component-and-visit) per invocation. The witness checks the commands issued by the unit and how it uses their replies. The [resource protocol](Core.md#protocol) checks whether those replies were correct.

## Width

The width of a completed invocation is the number of command and reply pairs in its ordered history. Each pair occupies one [packet](Core.md#packet). The visit consumes one claim and sends width + 1 packets, including a final trailer.

## Profile

A [profile](../ZoltraakEVM/ZkEvm/EVM/Lowering/Profile.lean#L8-L31) consists of two finite sets D and F of possible [widths](#width) before the outer fault handler. D covers ordinary completion and F covers exceptions. An explicit REVERT can complete ordinarily. An exception interrupts the unit.

For sets A and B write A + B = {a + b | a ∈ A, b ∈ B}. A branch takes the union in each coordinate. [Sequencing](../ZoltraakEVM/ZkEvm/EVM/Lowering/Profile.lean#L56-L72) gives (D₁ + D₂, F₁ ∪ (D₁ + F₂)). If the first action throws, the second action issues no commands. Bounds may include widths that cannot occur, for example when two branches depend on the same value.

The [outer fault handler](../ZoltraakEVM/ZkEvm/EVM/Lowering/OneShot.lean#L44-L81) adds two interactions at the root, inspecting the parent and leaving the frame. Returning to a caller adds two more, pushing zero and fetching the caller’s next opcode. If that push fails, the invocation has no completed history. Thus W = D ∪ (F + {2, 4}) covers every completed invocation.

## Conformation

The [selector](../ZoltraakEVM/ZkEvm/EVM/Lowering/OneShot.lean#L35-L42) assigns one [conformation](Core.md#one-shot-conformation) to each distinct member of W from the [profile](#profile). For width n, the [row predicate](../ZoltraakEVM/ZkEvm/EVM/Lowering/OneShot.lean#L9-L33) unfolds exactly n commands. Each command must match the next packet and the reply determines the continuation. At zero remaining commands the script must return the claimed output with no history left. Merely choosing the right width cannot justify an incorrect command, reply-dependent branch or result.

For ADD, D = {4} and F = {1, 2, 3}. The five tags select widths 4, 3, 5, 6 and 7 in that order. The successful path and a root fault after two pops both use width 4. The [specialized ADD witness](EVM.md#add-lowering) gives them distinct tags.

## Coverage and cost

[Dispatch coverage](../ZoltraakEVM/ZkEvm/EVM/Lowering/Table.lean#L74-L87) and [row correctness](../ZoltraakEVM/ZkEvm/EVM/Lowering/OneShot.lean#L83-L94) give a witness for every byte, entry and every native target. [One visit](../ZoltraakEVM/ZkEvm/EVM/Lowering/Table.lean#L89-L99) suffices for each accepted local invocation. [Whole-message equivalence](../ZoltraakEVM/ZkEvm/EVM/Lowering/Table.lean#L101-L105) states that EVM acceptance is equivalent to a finite run of these witnesses with the same result and final resource state.

Counting distinct widths in the [opcode profiles](../ZoltraakEVM/ZkEvm/EVM/Lowering/Table.lean#L10-L30) gives 974 installed opcode IDs. The counts include conservative alternatives and all fault-only bytes. Entry uses one tag. Native execution has ten widths per target. Both use separate dispatch paths outside these 974 IDs.

| Tags per byte | Bytes | Opcodes |
|---:|---:|---|
| 2 | 107 | Fault-only bytes |
| 3 | 1 | JUMPDEST |
| 4 | 90 | Includes PUSH, DUP and SWAP families |
| 5 | 34 | Includes ADD, SLOAD and TSTORE |
| 6 | 10 | STOP, ADDMOD, MULMOD, CALLDATACOPY, CODECOPY, MLOAD, SSTORE, JUMPI, MCOPY, LOG1 |
| 7 | 3 | EXTCODECOPY, RETURNDATACOPY, LOG2 |
| 8 | 2 | LOG3, REVERT |
| 9 | 1 | LOG4 |
| 11 | 1 | RETURN |
| 12 | 1 | SELFDESTRUCT |
| 15 | 2 | CREATE, CREATE2 |
| 17 | 4 | CALL, CALLCODE, DELEGATECALL, STATICCALL |

The [call profile](../ZoltraakEVM/ZkEvm/EVM/Lowering/FramePorts.lean#L15-L44) combines optional amount and static checks, delegation, entry failure, transfer and child dispatch. The four CALL opcodes share this bound. Specializing by opcode could remove unreachable widths. A single tag can still contain expensive pure computation or several reply-dependent branches. These counts measure ID use only. Field constraints, resource implementations and any later splits require separate estimates.

## Packed dispatch

The [two-byte layout](Core.md#two-byte-dispatch) assigns address b + 256t to opcode byte b and local tag t. [The maximum is 17 tags and installed addresses are injective](../ZoltraakEVM/ZkEvm/EVM/Lowering/Packed.lean#L11-L30). All 256 possible guesses for each byte are reserved, including guesses without an installed tag.

[Packed acceptance](../ZoltraakEVM/ZkEvm/EVM/Lowering/Packed.lean#L32-L49) fixes the opcode byte selected by the caller and quantifies over the guessed high byte. A guess is accepted for some high byte exactly when the corresponding local witness accepts. The [whole-message theorem](#coverage-and-cost) uses the local witnesses. Wiring every caller and resource component into one physical RCS network remains open.
