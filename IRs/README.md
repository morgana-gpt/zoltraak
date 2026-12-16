# IR command reference

Start with the [current concrete design and roadmap](Concrete-design.md):
execution flow, opcode sharing/fusion policy, precompile call/return,
component-family map and implementation/proof milestones.

The [concrete circuit implementation](Concrete.md) is being built to replace the semantic worker predicates. It compiles explicit gates and ports to the Rust RCS backend.

The [concrete trie work reference](Concrete-trie-work.md) lists the current
paired-work/cursor messages, shared/individual opening, shared/distinct
branches, maximal jumps, basic frontiers, measured costs and outstanding
traversal obligations.

The [earlier semantic design and Morglir comparison](Design.md) describes a
different component model; its 25-ID table is not the current circuit layout.

The earlier [semantic program with fixed port counts](Fixed.md) specifies the public input and the determinism-or-Keccak-collision theorem. The [earlier batch authenticator](Roots.md) explains the trie encoding.

The earlier [Scalar EVM lowering to AbstractPermCS](Scalar.md) gives its
semantic resource implementation, proofs and component layout.

See [EVM message execution on IR4](EVM.md) for the executable Osaka implementation and its acceptance theorem.

See [Declared RAMlets and KV](Declared.md) for the current scalar resource protocol, checkpoint semantics and journal lowering.

See the [Morglir EVM review](Morglir.md) for reuse decisions and the original storage plan.

Start with [Three IRs and their lowering witnesses](Core.md). The prototype lowers deterministic functions to [IR4](Core.md#ir4) and links a [frame manager](Core.md#frame-manager) to obtain [plain RCS](Core.md#plain-rcs). See the [composition theorem](Core.md#composition-theorem) for the precise guarantee.

## Earlier slice hierarchy

The remaining pages describe the earlier sequential model. Its IR4 is a separate language.

Start with the [application](IR4.md#application). A [step](IR4.md#step) describes one proposed transition of that application. An [execution](IR4.md#execution) connects legal steps, and a [trace](IR4.md#trace) records their ordered commands for resource checking.

[Lean source directory](../ZoltraakEVM/ZkEvm/IR) · [Lowering proofs and costs](../ZoltraakEVM/LOWERINGS.md) · [Jaune alignment](Jaune.md)

## Slice compilation process

1. [IR4](IR4.md) defines [claim acceptance](IR4.md#claim-acceptance). [Conformations](Conformations.md) assign each [step](IR4.md#step) a fixed-port implementation and bind its ordered commands to numbered packets.
2. [Slice lowering](IR4-lowering.md) turns immutable [slices](IR4.md#slice) into reads through [descriptors](IR4-lowering.md#descriptor) and routes operations to IR3 histories.
3. [Journal lowering](IR3-lowering.md) expands restores into bounded [journal visits](IR3-lowering.md#journal-visit). [Stack lowering](IR2-lowering.md) and [cell lowering](IR1-lowering.md) produce the resource messages.
4. [IR0](IR0.md) checks one tagged balance for control, packets and resources.

**Proof status.** The extended path is implemented as Lean relations. Its [new statements](Obligations.md) are propositions awaiting proofs. The [proved base hierarchy](../ZoltraakEVM/LOWERINGS.md) is retained separately.

## Where to look

Start with [IR4 commands](IR4.md) to write an application. Read from IR0 upward to see what each abstraction adds. The number on a lowering page denotes its source level.

| Layer | Command reference | Lowering |
|---|---|---|
| IR4 | [Hot state, local names, cold fields, shared stores and calls](IR4.md) | [Resolve names and lifetimes](IR4-lowering.md) |
| IR3 | [Transactional stores and snapshots](IR3.md) | [Compile the undo journal](IR3-lowering.md) |
| IR2 | [Typed Stacklets](IR2.md) | [Assign RAM addresses](IR2-lowering.md) |
| IR1 | [RAMlets and ordinary KV](IR1.md) | [Issue timestamped cells](IR1-lowering.md) |
| IR0 | [Local constraints and tagged permutations](IR0.md) | Target |

## Quick lookup

| Concept | Definition |
|---|---|
| IR4 semantics | [Hot state](IR4.md#hot-state) · [Result](IR4.md#result) · [Step](IR4.md#step) · [Program](IR4.md#program) · [Claim acceptance](IR4.md#claim-acceptance) |
| IR4 operations | [Command list](IR4.md#command-list) · [Request list](IR4.md#request-list) · [Reply](IR4.md#reply) |
| Resource ownership | [Frame](IR4.md#frame) · [Local name](IR4.md#local-name) · [Shared store](IR4.md#shared-store) · [Region](IR4.md#region) · [Slice](IR4.md#slice) |
| Implementation | [Component](Conformations.md#component) · [Family](Conformations.md#family) · [Conformation](Conformations.md#conformation) · [Visit](Conformations.md#visit) · [Planner](Conformations.md#planner) |
| Resource operations | [Scoped history](IR3.md#scoped-history) · [Stacklet history](IR2.md#stacklet-history) · [History](IR1.md#history) · [Program constructors](IR1.md#program-constructors) |
| IR0 messages | [Control ticket](IR0.md#control-ticket) · [Numbered packet](IR0.md#numbered-packet) · [Cell token](IR0.md#cell-token) · [Balance](IR0.md#balance) |
