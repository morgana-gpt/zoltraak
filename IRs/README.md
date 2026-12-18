# IR and implementation reference

The current priority is the [fastest full-block path and load-balancing
decision](Full-block-next-steps.md): reuse the broader original EVM pipeline,
establish real signed-block execution, and measure its actual component frames
before choosing another transport. The [block engineering inventory](Original-EVM-full-block-path.md)
and [typed outer composition](Original-EVM-block-composition.md) separate the
implemented message proof from the missing transaction/block work.

Earlier performance work is described in the [prover design](Prover-design.md),
with [controlled scaling measurements](Prover-scaling.md).

For the current concrete EVM library, read:

1. [Opcode implementation guide](Concrete-opcodes.md): abstraction level,
   terminology, execution/fault flow and a map of opcode families.
2. [System design and roadmap](Concrete-design.md): frame management,
   resources, state authentication, precompiles and public message boundaries.
3. [Component catalogue and source links](Concrete.md#implementation-sources):
   physical component families, Lean/DSL implementations and measured costs.

The [optimization backlog](Concrete-optimization-backlog.md) records agreed
design-review suggestions for the next optimization pass. These entries are
deferred work, separate from current implementation descriptions and costs.

The [concrete trie work reference](Concrete-trie-work.md) documents state
authentication messages, paired traversal and its remaining refinement targets.

[Typed message proofs](Concrete-message-proof.md) describe the runnable proof
boundary. The [matrix-graph integration](Concrete-vspark-integration.md) records
the current backend, its binding checks and controlled cold/warm measurements.
The [component-population report](Concrete-load-balance.md) separates visit
distribution, hypothetical batch occupancy and actual commitment packing.
The [program optimization snapshot](Concrete-finalization-pass.md) records
the refreshed catalogue, composed executions and measured backend proofs.
The [inactive-component prover note](Prover-inactive-components.md) explains
the exact folding identity and its measured effect without changing proof bytes.
The [combined prover measurements](Prover-overhead.md) include the support cache
and report construction costs separately from proving.
The [one-to-four-copy scaling study](Prover-scaling.md) measures the remaining
fixed cost with one key and exact closed workload repetitions.
The [32-bit hash packing](Concrete-packed-u32.md) and
[static memory-pair cancellation](Concrete-static-memory-pairs.md) describe
subsequent program changes; their individual measurements identify the earlier
catalogue used for comparison. The [MODEXP engine](Concrete-modexp-engine.md)
connects admitted native requests to certified arithmetic and stable output.

The [journal-head review](Concrete-journal-head.md) records the chronology and
checkpoint invariant. The [implemented frontier](Concrete-journal-frontier.md)
and [journal clearing](Concrete-journal-zero.md) now close the retained messages;
their resource/refinement theorems remain open.

## Abstract specifications

[Three IRs and their lowering witnesses](Core.md) defines deterministic
functions, resource components and their composition witnesses. Its
[composition theorem](Core.md#composition-theorem) states the abstract guarantee.
The concrete opcode library uses the PermCS interface described in its
[constraint-system reference](Concrete.md#constraint-system-level).

[Declared RAMlets and KV](Declared.md) describes scalar resource declarations,
checkpoint semantics and journal lowering.

## Earlier semantic implementations

These references describe earlier models, not the current circuit layout:

- [Semantic design and Morglir comparison](Design.md): the earlier 25-ID model.
- [Fixed-port semantic program](Fixed.md): public input and the
  determinism-or-Keccak-collision statement; [batch authenticator](Roots.md):
  the earlier trie encoding.
- [Scalar EVM lowering to AbstractPermCS](Scalar.md): semantic resource
  implementation, proofs and component layout.
- [EVM message execution on IR4](EVM.md): the executable Osaka semantics and
  its acceptance theorem.
- [Morglir review](Morglir.md): reuse decisions and the original storage plan.

## Earlier slice hierarchy

The remaining pages describe the earlier sequential model. Its IR4 is a separate language.

Start with the [application](IR4.md#application). A [step](IR4.md#step) describes one proposed transition of that application. An [execution](IR4.md#execution) connects legal steps, and a [trace](IR4.md#trace) records their ordered commands for resource checking.

[Lean source directory](../ZoltraakEVM/ZkEvm/IR) · [Earlier lowering proofs and costs](IR1-lowering.md) · [Jaune alignment](Jaune.md)

## Slice compilation process

1. [IR4](IR4.md) defines [claim acceptance](IR4.md#claim-acceptance). [Conformations](Conformations.md) assign each [step](IR4.md#step) a fixed-port implementation and bind its ordered commands to numbered packets.
2. [Slice lowering](IR4-lowering.md) turns immutable [slices](IR4.md#slice) into reads through [descriptors](IR4-lowering.md#descriptor) and routes operations to IR3 histories.
3. [Journal lowering](IR3-lowering.md) expands restores into bounded [journal visits](IR3-lowering.md#journal-visit). [Stack lowering](IR2-lowering.md) and [cell lowering](IR1-lowering.md) produce the resource messages.
4. [IR0](IR0.md) checks one tagged balance for control, packets and resources.

**Proof status.** The extended path is implemented as Lean relations. Its [new statements](Obligations.md) are propositions awaiting proofs. The [proved base hierarchy](IR1-lowering.md) is retained separately.

## Where to look

For the earlier sequential model, [IR4 commands](IR4.md) lists the application interface. Read from IR0 upward to see what each abstraction adds. The number on a lowering page denotes its source level.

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
