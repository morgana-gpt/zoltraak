# Lowering EVM deterministic units to IR4

The [typed backend](Backend.md) uses the unit proofs here and groups visits by bank access count. The packed opcode layout below remains separate.

A [deterministic unit](EVM.md#deterministic-unit) executes one opcode through the next dispatch or the end of the message. Entry and native execution are also deterministic units. Each defined opcode has a client that uses one [IR4 visit](Core.md#component-and-visit). All clients use the same [recovery component](#shared-recovery) on faults. The client checks the commands issued by the unit and how it uses their replies. The [resource protocol](Core.md#protocol) checks whether those replies were correct.

The next resource layer is [declared RAMlets and KV](Declared.md). Its [link theorem](Declared.md#evm-resource-translator) states the contract for the EVM resource translator.

## Width

The width of a completed invocation is the number of command and reply pairs in its ordered history. Each pair occupies one [packet](Core.md#packet). A visit consumes one claim. Its active packets consist of the command and reply pairs plus a final trailer.

## Profile

A [profile](../ZoltraakEVM/ZkEvm/EVM/Lowering/Profile.lean#L8-L31) consists of two finite sets D and F of possible [widths](#width) before the outer fault handler. D covers ordinary completion and F covers exceptions. An explicit REVERT can complete ordinarily. An exception interrupts the unit.

For sets A and B write A + B = {a + b | a ∈ A, b ∈ B}. A branch takes the union in each coordinate. [Sequencing](../ZoltraakEVM/ZkEvm/EVM/Lowering/Profile.lean#L56-L72) gives (D₁ + D₂, F₁ ∪ (D₁ + F₂)). If the first action throws, the second action issues no commands. Bounds may include widths that cannot occur, for example when two branches depend on the same value.

## Conformation

An [installed dispatch](../ZoltraakEVM/ZkEvm/EVM/Lowering/Routing.lean#L11-L38) has a nonempty D in its [profile](#profile). Lean proves that every omitted dispatch throws immediately. No component is installed for any of those bytes.

An installed [client](../ZoltraakEVM/ZkEvm/EVM/Lowering/Routing.lean#L40-L71) has one pessimistic [conformation](Core.md#one-shot-conformation) and one optimistic conformation per width in D. The [selection rule](../ZoltraakEVM/ZkEvm/EVM/Lowering/Padded.lean#L34-L46) is as follows.

- Tag 0 covers any exception and any ordinary completion whose next opcode is undefined. Its capacity is max(D ∪ F). The client checks the commands up to the exception or through the fetch of the undefined byte.
- Each positive tag covers an ordinary completion at its specified width, ending in a root result or another installed dispatch. [All slots are active](../ZoltraakEVM/ZkEvm/EVM/Lowering/Padded.lean#L59-L65).

A [slot](../ZoltraakEVM/ZkEvm/EVM/Lowering/Padded.lean#L8-L19) holds one numbered packet or is inactive. For capacity c and history length n, the table emits n + 1 active packets and c − n inactive slots. [Row correctness](../ZoltraakEVM/ZkEvm/EVM/Lowering/Padded.lean#L67-L100) proves that discarding inactive slots and checking the numbered packets accepts exactly the histories of the deterministic script. This is a typed interface. The physical encoding of inactive slots still belongs to the resource lowering.

For ADD, D = {4} and F = {1, 2, 3}. Both tags have capacity four. If the first pop fails, tag 0 checks one pop and leaves three slots inactive. If both pops and the push succeed but the fetch returns an undefined byte, tag 0 checks all four interactions. The ADD has completed and its effects precede the fault. If the fetch returns a defined byte, tag 1 checks the same four interactions.

## Shared recovery

[One component](../ZoltraakEVM/ZkEvm/EVM/Lowering/Routing.lean#L73-L81) handles every fault. It inspects the parent and leaves the frame. At the root, two slots are inactive. With a suspended caller it also pushes zero and fetches the caller’s next opcode. A failed recovery push rejects the history. An undefined byte fetched during recovery routes back to the same component.

The [invocation relation](../ZoltraakEVM/ZkEvm/EVM/Lowering/Shared.lean#L11-L32) distinguishes two cases. An exception appends recovery to the current invocation using its original registers. A successfully fetched undefined byte goes directly to recovery at the next deterministic unit boundary using the updated registers. The byte remains in the semantic trace, so it accounts for exactly the same execution budget as before. It has no client visit.

[Local equivalence](../ZoltraakEVM/ZkEvm/EVM/Lowering/Shared.lean#L34-L70) preserves every ordered history, including replies that the resource protocol might reject. [Whole-message equivalence](../ZoltraakEVM/ZkEvm/EVM/Lowering/Shared.lean#L72-L95) preserves acceptance, the result and the final resource state.

## Coverage and cost

Summing the [installed tag count](../ZoltraakEVM/ZkEvm/EVM/Lowering/Routing.lean#L83-L84) across the 256 [opcode profiles](../ZoltraakEVM/ZkEvm/EVM/Lowering/Table.lean#L10-L30) gives 353 opcode IDs and one additional shared recovery ID. The earlier [width-based witness](../ZoltraakEVM/ZkEvm/EVM/Lowering/OneShot.lean#L35-L42) used 974 opcode IDs by counting recovery interactions inside each opcode. Entry uses two tags and native execution uses eight per target, outside both opcode counts.

| Tags per byte | Bytes | Opcodes |
|---:|---:|---|
| 0 | 107 | Undefined bytes including INVALID |
| 2 | 138 | All other defined bytes, including ADD, PUSH, DUP and SWAP |
| 3 | 1 | SSTORE |
| 4 | 3 | STOP, REVERT, SELFDESTRUCT |
| 8 | 1 | RETURN |
| 9 | 6 | CREATE, CREATE2, CALL, CALLCODE, DELEGATECALL, STATICCALL |

The largest families still use conservative ordinary completion widths. These counts measure IDs. They do not estimate field constraints or resource implementation costs.

## Packed dispatch

The [two-byte layout](Core.md#two-byte-dispatch) uses address b + 256t for opcode byte b and tag t. [Installed addresses are unique](../ZoltraakEVM/ZkEvm/EVM/Lowering/FaultDispatch.lean#L7-L40). The [shared recovery ID](../ZoltraakEVM/ZkEvm/EVM/Lowering/FaultDispatch.lean#L42-L48) is 65536, outside the entire two-byte space, including uninstalled guesses.

[Packed acceptance](../ZoltraakEVM/ZkEvm/EVM/Lowering/FaultDispatch.lean#L68-L79) allows the caller to guess the high byte. A fetched opcode has an optimistic destination exactly when some local tag exists. The typed proof uses this condition explicitly. A physical implementation can rely on the destination consuming the jump. Linking all callers, recovery and resources into one physical RCS network remains open.
