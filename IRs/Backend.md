# Earlier bank prototype for AbstractPermCS

The [scalar lowering](Scalar.md) supersedes this prototype for resource implementation. The bank theorem below uses collection-valued cells.

One program accepts a [full claim](#full-claim) exactly when the [EVM interpreter](EVM.md) terminates with the claimed result and final store. The [proof](../ZoltraakEVM/Integration/Backend.lean#L10-L13) works for every fixed choice of Keccak and precompile functions. It requires no resource implementation witness from the caller.

## Full claim

A [full claim](../ZoltraakEVM/ZkEvm/EVM/Backend/Uniform.lean#L10-L16) contains the EVM input, result and final store. The input supplies the entry dispatch, registers and initial store. Acceptance means that some finite amount of interpreter fuel suffices. Fuel measures interpreter recursion. The EVM gas counter lives in the registers.

## Public claim

A [public claim](../ZoltraakEVM/ZkEvm/EVM/Backend/Uniform.lean#L217-L225) contains an entry, initial root, result and final digest. The declaration supplies a private [full claim](#full-claim) and evidence that the initial root opens to its input. The entry and result must agree and the scheme must map the final store to the claimed digest.

The [public claim theorem](../ZoltraakEVM/Integration/Backend.lean#L17-L35) assumes an endpoint scheme. Its binding property implies that two accepted claims with the same initial root agree on result and final digest or their opening evidence contains a Keccak collision. Implementing and proving the opening scheme remains separate work.

## Bank

A [bank](../ZoltraakEVM/ZkEvm/EVM/Backend/Bank.lean#L9-L38) is a typed memory cell representing one part of an EVM store. There are fourteen banks.

| Banks | Contents |
|---|---|
| environment, original, root, mode | Execution environment, original world, root checkpoint and entry mode |
| journal, codes | Current rollbackable state and loaded code |
| context, image, calldata, stack, memory, returnData | Six fields of the active frame |
| parents, trail | Suspended frames and undo records |

The [encoding](../ZoltraakEVM/ZkEvm/EVM/Backend/Bank.lean#L70-L84) is injective. Keeping the banks separate lets a dispatch touch only the fields it uses. A bank can contain a complete collection. For instance, a stack update still acts on an array.

## Command expansion

A [command expansion](../ZoltraakEVM/ZkEvm/EVM/Backend/Expand.lean#L97-L132) is a local script of bank reads and writes that returns a command reply. A read supplies a value to the rest of the script. A write supplies the next value of a bank. The [command theorem](../ZoltraakEVM/ZkEvm/EVM/Backend/Correct.lean#L61-L66) identifies the reply and resulting store with those of the EVM handler. The [trace theorem](../ZoltraakEVM/ZkEvm/EVM/Backend/Trace.lean#L46-L53) extends this to ordered command histories.

## Dispatch visit

A [dispatch visit](../ZoltraakEVM/ZkEvm/EVM/Backend/Compile.lean#L14-L24) checks one [deterministic unit](EVM.md#deterministic-unit), its command history and its [command expansions](#command-expansion). The [internal bound](../ZoltraakEVM/ZkEvm/EVM/Backend/Bounds.lean#L138-L157) is 19 commands times 22 bank accesses. This counts local accesses before forwarding.

The [cache](../ZoltraakEVM/ZkEvm/EVM/Backend/Cache.lean#L122-L159) emits a read for a bank exactly when the first access to it is a read. It emits a write exactly when the visit writes that bank, using the last value written. Local replay checks intermediate values. For example, two pops followed by a push use one stack read and one stack write. A guessed local initial value cannot influence a read before the first write without a matching external read.

## Control ticket

A [control ticket](../ZoltraakEVM/ZkEvm/Lowering/ScalarClient.lean#L19-L41) contains a visit number, the next memory timestamp and the control value. Each [dispatch visit](#dispatch-visit) increments the visit number by one and the timestamp by its emitted access count. Increasing visit numbers exclude disconnected cycles, including cycles of visits with no accesses.

## Declaration

The [declaration](../ZoltraakEVM/ZkEvm/Lowering/ScalarClient.lean#L113-L129) consumes the unique claim. It sends the initial [control ticket](#control-ticket) and one initial token per [bank](#bank). It receives the terminal ticket and each final token. The [uniformity proof](../ZoltraakEVM/ZkEvm/EVM/Backend/Uniform.lean#L121-L149) allows all claims to use the same program. Only the declaration ports depend on the claimed stores.

## Component layout

The [inline compilation theorem](../ZoltraakEVM/ZkEvm/Lowering/ScalarClient.lean#L215-L224) connects ticket balance and [memory token balance](Inline.md#scalar-memory) to a control execution and an ordered memory execution.

| Component | IDs | Sends | Receives |
|---|---:|---:|---:|
| [Declaration](#declaration) | 1 | 15 | 16 including the claim |
| [Dispatch visit](#dispatch-visit) with w emitted accesses | 29 possible widths, 0 ≤ w ≤ 28 | 1 + w | 1 + w |
| Separate read or write | 0 | 0 | 0 |

The 30 IDs classify visits by width. This proof combines opcodes of equal width into one relation and can include unreachable widths. The [packed opcode layout](EVM-lowering.md#packed-dispatch) is a separate implementation choice. The table gives no estimate of field constraints or SIMD efficiency.

## Remaining implementation work

AbstractPermCS allows arbitrary typed relations. The [bank](#bank) implementation still performs collection operations inside a visit, including memory copies, code indexing and journal rewind. A field backend needs word-addressed RAMlets, stacklets, per-key storage, loops for variable work and concrete accelerator interfaces. The [declared resource proof](Declared.md#scalar-backend) handles scalar certificates independently. The EVM theorem above uses the bank representation directly. It does not establish equivalence to Jaune.
