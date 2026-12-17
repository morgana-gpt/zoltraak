# Concrete EVM design and roadmap

For opcode-level reading, start with the [opcode implementation guide](Concrete-opcodes.md). It defines components, conformations and numeric labels, then maps each opcode family to its detailed description and implementation.

Start here for the current implementation. The [catalogue](Concrete.md)
lists physical components and costs; this page explains how those components
form the system. The earlier [25-ID semantic design](Design.md) is a separate
specification and does not describe the concrete circuit layout.

The goal is an executable component library for admitted EVM **message
execution**, including nested calls and state authentication, with initial
frame gas below 2³². Bigint-multiplication precompiles are outside the current
implementation goal. Ordinary integer opcodes remain in scope. Full Ethereum
transaction admission and fee settlement are separate work. The admitted
message state follows that transaction prelude; sender nonce/authorization
and initial access-list effects precede its journal checkpoint. Message
value/creation/touch effects are inside checkpoint 0.

[Architecture](#definition-2-specification-and-concrete-implementation) ·
[Opcode sharing/fusion](#definition-3-sharing-inlining-and-opcode-fusion) ·
[Precompile calls](#definition-5-call-and-precompile-execution) ·
[Family map](#definition-6-component-family-map) ·
[Implementation audit](Concrete-library-audit.md) ·
[Roadmap](#definition-7-roadmap-and-completion-criteria)

## Definition 1. Component, visit and execution

A **component** is one fixed local constraint matrix with fixed numbers of
incoming and outgoing permutation messages. A **visit** supplies its witness
and actual messages once. Different visits of the same component use the
same matrix. The whole proof matches messages with multiplicity; the order
in which the witness lists visits is immaterial.

Older pages and identifiers also use **worker** for a component; it has no
separate technical meaning. A **component family** is a set of related
component definitions, rather than a single visit.

An **EVM frame** is one bytecode or precompile invocation, with a fresh
frame ID, RAM, stack and less frequently accessed frame fields. Its
[hot-control message](Concrete-resources.md#execution-control) carries the
next opcode byte, PC, gas, stack height, code/frame IDs and paid-memory extent.
That message selects its next executable opcode transition. A suspended
parent has no runnable hot-control message until its child returns.

An EVM execution therefore has one semantic control timeline, while its
constraint witness is a graph of component visits. Pure helper calls,
buffer declarations and authentication subtrees do not require extra EVM
call frames.

## Definition 2. Specification and concrete implementation

The [three-IR design](Core.md) separates two implementation witnesses:

1. A deterministic function, possibly requesting resources, receives a
   bespoke implementation by one or more components.
2. Its resource protocol receives a concrete implementation using histories,
   journals, frames and permutation messages.

The concrete library implements their boundary:

```text
Deterministic functions + resource specifications
                  |
       explicit implementations and later refinement witnesses
                  |
Finite opcode/helper matrices + inline resource ports
                  |
Copy/hash loops, frame/rollback protocol, trie authentication
                  |
Concrete PermCS + distinguished Keccak-f
```

Lean describes finite gates and ports. Rust compiles them into Boolean
matrices and runs witness kernels. New bodies are explicit implementations;
the complete refinement connection is still unfinished. This is not an
automatic compiler from arbitrary Lean EVM semantics into efficient circuits.
The [proof boundary](Concrete.md#proof-boundary) separates existing local
results from the remaining exporter/compiler and EVM-equivalence proofs.

## Definition 3. Sharing, inlining and opcode fusion

These are three different implementation choices:

| Choice | Current policy and example |
|---|---|
| Inline work inside one opcode component | Gas, scalar arithmetic, stack/RAM/KV accesses and successor fetch are combined when small. ADD uses two stack-cell interactions and one code-word interaction in one visit; there is no separate Fetch or resource-read component. |
| Share a physical component across opcode bytes | A checked byte parameter selects a small related family: DUP1…DUP16, SWAP1…SWAP16, PUSH widths, getters or LOG topic counts. This reduces matrix IDs while retaining exact opcode checks. |
| Fuse consecutive EVM opcodes into one component | This is not part of the current concrete baseline. There is no general block-fusion pass or claim that arbitrary adjacent opcodes are already merged. |

The selected lowering approach splits large operations into component
subprograms and inlines small fixed work. It does not need a second generic
mechanism for arbitrary opcode-sequence fusion. A future bespoke fused block
would need its own implementation/refinement witness and a measured benefit;
the roadmap below does not depend on it.

An opcode's **conformations** are alternative matrices implementing its
valid cases: for example, already-paid memory, growing memory, and the rare
exceptional path. Each consumes the same actual fetched opcode byte.
The witness chooses a valid physical matrix; the predecessor does not guess
its conformation. Related pessimistic bodies can also be shared.
Undefined successors lead to one shared fault body, with no matrix for each
undefined byte. [Dispatch and family membership](Concrete-control.md#opcode-family)
give the precise interface.

The opcode byte is data on a PermCS control channel. Physical matrix IDs
are separate. This sharing uses witness-dependent message labels; it is
broader than an RCS interface with witness-independent call sets.
Named pure helpers use fixed physical callee IDs and checked input/output
receipts. Their invocation creates constraint visits, not EVM frames.

## Definition 4. Shared resource subprograms

An opcode can emit a job and save a continuation while several bounded
components implement it. The completion resumes that same opcode or caller.

| Resource or job | Principal implementation | Families |
|---|---|---|
| Stack, RAM and frame fields | Timestamped histories, with accesses inline in the owning opcode. Fresh frame IDs separate resources; declaration batches provide initial/final values. | [Resources](Concrete-resources.md), [stack/control](Concrete-control.md) |
| Persistent/transient state and warmth | Separate typed KV namespaces. Actual writes inline undo entries; rollback restores them back to a saved journal mark. | [Storage](Concrete-storage.md), [account accesses](Concrete-account-opcodes.md), [rollback](Concrete-frames.md#definition-8-rollback-and-copy-continuations) |
| Byte copying | One reusable engine for MCOPY, calldata/code copies, return copies, snapshots and identity. Fixed 32 alignment conformations, masked tail/zero-fill and backward overlap handling. | [Copy engine](Concrete-copy.md), [opcode clients](Concrete-copy-opcodes.md) |
| Byte hashing and code loading | Shared block/tail jobs call Keccak-f. Code loading also constructs the JUMPDEST bitmap once; jumps perform a bitmap lookup. | [Keccak jobs](Concrete-keccak-slices.md), [code loading](Concrete-code-loading.md), [immutable code manifests](Concrete-code-manifest.md), [jumps](Concrete-control.md#jump-destination-bitmap) |
| Trie authentication | Shared/individual node openings, cached references, shared/distinct/mixed branches, maximal path jumps and unchanged frontiers. Executable account/storage coordinators close recursive traces and bind actual initial/final KV histories and code manifests; [public root binding](Concrete-root-state.md) supplies the enclosing obligation. | [Traversal map](Concrete-trie-work.md), [account coordinator](Concrete-trie-account-traversal.md), [storage coordinator](Concrete-trie-storage-traversal.md), [node parsing](Concrete-trie-nodes.md), [leaf decoding](Concrete-trie-leaves.md) |

Resource names in this table describe protocols, not independent components
for every read/write. Ownership covers all possible channel messages,
including call destinations; [composition](Core.md#explicit-component-ids)
must prevent another component family from impersonating a private resource.

## Definition 5. CALL and precompile execution

A **precompile invocation** is an EVM child frame entered by the ordinary
CALL-family protocol, whose body is a dedicated native-address driver rather
than bytecode. Its address is not an EVM opcode and not a physical matrix ID.

```text
CALL-family opcode
  -> authenticate stack arguments; charge memory growth
  -> resolve account/code/native target; charge access/value costs
  -> check depth/balance; forward gas; save parent continuation/undo mark
  -> allocate and initialize fresh child
       ordinary code: emit child hot control with its first opcode
       precompile:    emit native-control request with address and child gas
  -> execute bytecode or precompile driver
  -> ordinary frame halt with status, remaining gas and stable output slice
  -> shared return/rollback and output-copy protocol
  -> resume parent, with result word and full return-data descriptor
```

The [preparation](Concrete-calls.md#definition-1-call-preparation),
[account/code resolution](Concrete-call-resolution.md) and
[child entry](Concrete-calls.md#definition-7-child-entry) are distinct bounded
stages. Warmth/value effects, static context, gas forwarding and rollback
are EVM call semantics; a pure hash helper does not implement those effects.
An original precompile target selects native execution before delegation
handling. A delegation to a precompile instead selects empty code under
the current declared profile.

Empty-code completion and depth/balance soft failure skip child allocation;
the diagram's child branch applies when code or a precompile actually runs.

The native-control request is
`[30, run, child, clock, address0, address1, addressTop32, gas, 0, 0, 0]`.
The authenticated input descriptor points to the suspended parent's RAM.
The parent cannot mutate those bytes while the child executes. The driver
charges its precompile price immediately, runs its subprogram, and emits
the same [halt record](Concrete-frames.md#definition-2-halt-record) as bytecode.

The [shared return consumer](Concrete-frames.md#definition-7-parent-resumption)
handles both kinds of child. It refunds remaining gas, sets the CALL result,
restores the journal on failure, copies the requested output prefix and
retains the full stable return-data view. Output cannot remain a borrowed
view of RAM that the parent will later overwrite.

| Precompile | Concrete body and output | Description |
|---|---|---|
| Identity, address 4 | Exact price, shared copy engine, stable child-RAM output. | [Identity child](Concrete-identity.md) |
| SHA-256, address 2 | Shared 64-byte loaders/padding, real pure compression calls, 32-byte output. | [SHA/RIPEMD drivers](Concrete-hash-precompiles.md) |
| RIPEMD-160, address 3 | Same transport, its own compression function and byte order, 32-byte padded output. | [Compression](Concrete-ripemd160-compression.md), [driver](Concrete-hash-precompiles.md) |
| BLAKE2F, address 9 | Parse 213 bytes; charge the round count; execute ten fixed schedule phases in a counted loop; return 64 bytes. | [BLAKE2F](Concrete-blake2f.md) |
| Bigint-multiplication precompiles | Dedicated address handlers/backends remain outside this implementation goal. Recognizing a native address does not supply its missing body. | [Coverage boundary](Concrete-control.md#implementation-status) |

SHA/RIPEMD/BLAKE compression is implemented by finite Boolean circuits.
Keccak-f remains a distinguished backend relation and witness kernel; no
Boolean Keccak permutation is generated. Other cryptographic accelerators
can be selected when their backend interfaces are settled.

Root calls have no parent continuation. Their
[hash admission wrappers](Concrete-root-hash-precompiles.md) and
[root identity/result adapters](Concrete-root-native.md) accept immutable
input and produce root results. They reuse the same computation where
possible. Root identity can return its immutable input view directly;
child identity takes a snapshot before the mutable parent resumes.
[Root constructor completion](Concrete-root-creation-return.md) checks deposit/runtime installation before emitting its result directly. [Root settlement](Concrete-root-settlement.md) handles success/refunds or failure rollback before account cleanup. [Root setup](Concrete-root-admission.md) consumes owned message/environment authorizations, allocates resources and serializes initial code loading before entry resolution. [Root CALL](Concrete-root-call-entry.md) and [root CREATE](Concrete-root-creation-entry.md) perform target effects, initialize cold context and launch execution. [Public paired roots](Concrete-root-state.md) feed the account traversal. [Public output/log binding](Concrete-root-public.md) hashes actual settled output and the exact committed event prefix. [Literal context normalization](Concrete-admitted-message.md) and [auxiliary declarations](Concrete-root-auxiliary.md) bind the remaining initial values. Complete identity, ordinary bytecode/storage and [SHA/RIPEMD/BLAKE messages](Concrete-root-native-assembly.md) now close all resources, including authenticated code, changed roots and actual rollback. The [maintained whole-message boundary API](Concrete-message-witness.md) admits only literal public inputs, claimed roots/results and allocator endpoints. Declared opcode coverage and the literal-interface component library are implemented. [Nested CALL](Concrete-nested-call-assembly.md) and [root CREATE](Concrete-root-create-assembly.md) now close actual state/code/log/resource boundaries too. Cost review, selected compressed-context clients and full refinement remain later work.

## Definition 6. Component-family map

| System area | Current concrete families | Integration still required |
|---|---|---|
| Ordinary opcodes | [Arithmetic/integers](Concrete-integers.md), [stack/control/environment](Concrete-control.md), [memory](Concrete-resources.md#memory-opcode-component) | [EXP](Concrete-exponentiation.md) implemented; [ADDMOD/MULMOD](Concrete-modular-opcodes.md) and [recursive products](Concrete-integers.md#integer-product) implemented, with full call-tree efficiency review continuing. |
| Byte operations | [Copy clients](Concrete-copy-opcodes.md), [Keccak opcode](Concrete-keccak-opcode.md), [copy](Concrete-copy.md), [hash](Concrete-keccak-slices.md) | Remaining use sites/boundary linkage and marked cost improvements. |
| CALL and return | [Preparation/entry](Concrete-calls.md), [resolution](Concrete-call-resolution.md), [return/rollback](Concrete-frames.md), [root setup](Concrete-root-admission.md), [root CALL](Concrete-root-call-entry.md) | Complete public boundary implemented; nested CALL commit/rollback assemblies close. |
| CREATE and lifecycle | [Preparation](Concrete-creation.md), [address](Concrete-creation-address.md), [code](Concrete-creation-code.md), [launch](Concrete-creation-launch.md), [deployment/return](Concrete-creation-return.md), [root deployment](Concrete-root-creation-return.md), [root CREATE](Concrete-root-creation-entry.md), [SELFDESTRUCT](Concrete-selfdestruct.md), [logs](Concrete-log-opcodes.md) | Root CREATE deployment/failure and nested CALL assemblies close; review their costs before proof coupling. |
| State accesses | [Storage](Concrete-storage.md), [accounts](Concrete-account-opcodes.md), [resource namespaces](Concrete-resources.md#reversible-namespace-selection), [account traversal](Concrete-trie-account-traversal.md) | Complete storage and nested child commit/rollback assemblies close; efficiency review remains. |
| Precompiles | [Identity](Concrete-identity.md), [SHA/RIPEMD](Concrete-hash-precompiles.md), [BLAKE2F](Concrete-blake2f.md), [root adapters](Concrete-root-native.md), [closed root messages](Concrete-root-native-assembly.md) | Allowed native success/failure assemblies close; compressed-context clients when required and excluded bigint backends later. |
| State roots | [Parser](Concrete-trie-nodes.md), [openings](Concrete-trie-side-open.md), [paired branches](Concrete-trie-branch-pair.md), [mixed branches/paths](Concrete-trie-mixed-branch.md), [jumps](Concrete-trie-jump.md), [frontiers](Concrete-trie-frontier.md), [leaf decoders](Concrete-trie-leaves.md), [storage terminals](Concrete-trie-storage-value.md), [conditional discard](Concrete-trie-storage-discard.md), [account terminals](Concrete-trie-account-value.md), [account/storage routing](Concrete-trie-account-traversal.md), [public paired roots](Concrete-root-state.md) | Complete message boundaries close through the maintained witness API; semantic proofs deferred. |
| Literal context | [Admitted-message normalization](Concrete-admitted-message.md), [transient/warmth](Concrete-root-transient-warmth.md), [input/history](Concrete-root-input-history.md), [maintained declaration coordinator](Concrete-root-auxiliary.md) | Compressed commitment clients when required; transaction/prelude validation stays upstream. |
| Public output | [Settled output and committed logs](Concrete-root-public.md) | Complete public state/output/event boundaries close; receipt and fee encoding remain outside scope. |
| Compiler/proofs | [Finite component catalogue](Concrete.md), [efficiency review](Concrete-efficiency.md), [abstract witnesses](Core.md) | Combined compiler/port refinement and concrete message-execution equivalence, after implementation review. |

The actual Lean registry is
[`concreteComponentLibrary`](../ZoltraakEVM/ZkEvm/Circuit/Library.lean).
The [cost table](Concrete-costs.csv) is generated from the compiled matrices.
The [optimization snapshot](Concrete-finalization-pass.md) identifies the
export and compiler used for each measured catalogue, counting each body once.
Later changes include [packed hash intermediates](Concrete-packed-u32.md),
[memory-pair cancellation](Concrete-static-memory-pairs.md) and the
[MODEXP engine](Concrete-modexp-engine.md). Actual execution costs depend on
visit counts, native arithmetic/Keccak work and permutation transport; the
catalogue sum is not a transaction cost.

## Definition 7. Roadmap and completion criteria

| Stage | Status | Concrete next deliverable |
|---|---|---|
| Finite component/witness substrate | Implemented; overall proof connection open | Retain executable matrices and witnesses; avoid semantic interpreter predicates in the concrete table. |
| Ordinary opcode, frame, byte and allowed precompile bodies | Bodies implemented; costs under review | All 149 declared opcode bytes and all four allowed precompile families have concrete implementations. Review the large full-width product and EXP costs before proof coupling. |
| Remaining Osaka precompiles | In progress | MODEXP now has a complete native-request-to-halt engine with certified wide arithmetic; full public-message integration is being exercised. The other thirteen arithmetic-dependent precompile drivers remain open. |
| Journal chronology | Implemented; refinement proofs open | Bind rollback checkpoints and head transitions to authenticated execution clocks using the [head frontier](Concrete-journal-frontier.md). Seven complete message executions close, including unchanged-head checkpoints and repeated reverts. |
| Paired trie traversal and resource binding | Implemented and composed | Account traversal delegates exact role 2 work to the shared storage engine; code manifests follow actual histories. Complete storage/native/CREATE/nested-CALL assemblies close the enclosing public boundary. |
| Complete message boundary | Implemented for the literal admission interface | Setup consumes owned message/environment authorizations and completes the initial code catalogue. Root CALL/CREATE entry, constructor completion and settlement are implemented. Public paired-root and output/log gates are implemented. The maintained whole-message API accepts sixteen complete identity/storage/native/CREATE/nested-CALL witnesses with actual public roots/output/logs and no private endpoint assumptions. Cost review is next; commitment clients remain conditional on the selected public interface. |
| Efficiency closure | Ready for review, before deep proof integration | Start with the [deferred design-review backlog](Concrete-optimization-backlog.md), including zero-padded execution code. Review full call-tree costs, large multipliers/general memory growth and hash tails; measure tuple traffic, witness size, component IDs and vector occupancy. |
| Refinement and resource theorems | Later proof phase | Connect approved implementations to the deterministic/resource specifications and prove the complete accepted-message statement and execution bounds. |

The component-library implementation milestone includes complete admitted
message paths through these families. The maintained public-boundary checker
and sixteen constructed witnesses now exercise those paths, including state
changes, actual rollback, code deployment and committed/reverted logs.
The [implementation audit](Concrete-library-audit.md) records this scope and
the deferred proof/efficiency work.
Proof targets additionally require that a closed accepted witness implements
that execution and that two accepted answers agree unless actual distinct
Keccak preimages collide. The current component library does not yet establish
that theorem. [Current remaining work](Concrete.md#remaining-implementation)
and [proof boundaries](Concrete.md#proof-boundary) stay explicit.
