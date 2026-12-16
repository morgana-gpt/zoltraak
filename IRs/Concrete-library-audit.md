# Component-library implementation audit

## Definition 1. Implementation scope

The implementation milestone is the complete finite component library for the
[declared admitted-message profile](Concrete-design.md), including ordinary
EVM opcodes, nested frames, rollback, data structures and state/code
authentication. Initial frame gas is below 2³². The literal admission
interface fixes input/environment/history/warm-set values. Four native
families are included: identity, SHA-256, RIPEMD-160 and BLAKE2F.
Bigint-multiplication precompiles remain excluded.

The user deferred semantic proof coupling until efficiency review. This
milestone supplies actual gates, matrices, ports, witness kernels and
composition interfaces; it does not claim an EVM-equivalence theorem.
Transaction/prelude validation, fees, Jaune equivalence and a different
compressed-public-context interface retain their stated separate scope.

A [component](Concrete-design.md#definition-1-component-visit-and-execution)
is one matrix and its ports. A visit executes that component once. The
922-component catalogue is a library; execution cost counts actual visits,
not each definition once.

## Definition 2. Requirement-by-requirement evidence

| Required implementation | Authoritative evidence inspected | Result |
|---|---|---|
| Finite executable implementations rather than semantic predicates | The native Lean exporter emits finite gate lists and explicit ports; the Rust compiler checks references, resolves fixed pure calls and creates actual matrices/witness kernels. The complete fresh export compiles. | Implemented |
| Every declared ordinary opcode, with valid direct/normal and failure paths | [Coverage](Concrete-control.md#opcode-coverage) is 149/149. This includes full ordinary DIV/MOD/SDIV/SMOD, ADDMOD/MULMOD and EXP; undefined successors use shared fault dispatch. | Implemented |
| Appropriate representation widths and shared dispatch | [Scalar/profile widths](Concrete-efficiency.md), [integer products](Concrete-integers.md), [division buckets](Concrete-division-opcodes.md), [modular arithmetic](Concrete-modular-opcodes.md), [EXP](Concrete-exponentiation.md) and [narrow MUL ports](Concrete-mul-narrow.md). Physical IDs are distinct from checked logical opcode labels. | Implemented, costs recorded |
| RAM/stack/cold contexts, immutable slices, rollback KV and lifetimes | [Resource protocols](Concrete-resources.md), [copy](Concrete-copy.md), [storage](Concrete-storage.md), [frame return](Concrete-frames.md), [code](Concrete-code-loading.md) and the global fresh-owner channel. Accesses are inline; no per-read/write service is introduced. | Implemented and composed |
| Code and account/storage authentication | Actual code hash/scanner/manifests and [paired account/storage traversal](Concrete-trie-account-traversal.md) bind selected execution endpoints to public roots. [Storage leaf decoding](Concrete-trie-leaves.md#definition-1-parsed-value-and-role) rejects a zero-valued present leaf; zero storage uses absence. | Implemented and composed |
| Every allowed native family and the selected crypto boundary | [Identity](Concrete-identity.md), [SHA/RIPEMD](Concrete-hash-precompiles.md), [BLAKE2F](Concrete-blake2f.md), [root adapters](Concrete-root-native.md) and [complete native messages](Concrete-root-native-assembly.md). Keccak-f stays distinguished; no Boolean permutation is generated. | Implemented |
| Actual whole-message public/resource closure | The maintained [typed boundary API](Concrete-message-witness.md) checks all local equations and the entire padded multiset against only literal admission, fixed roots/results and allocator endpoints. Sixteen complete witnesses pass on the canonical export. | Implemented |
| Constructible creation and nested-call interfaces | [Root CREATE](Concrete-root-create-assembly.md) covers deployment, REVERT, fault, deposit and prefix rejection. [Nested CALL](Concrete-nested-call-assembly.md) covers committed/reverted child storage/logs, real undo and pre-child warmth preservation. | Composed without component changes |
| Reproducible build, export and cost catalogue | The documented native build/export path produces the exact reviewed source hash and per-component CSV; Cargo builds the maintained tool and APIs. | Verified |
| No premature proof integration | Refinement targets and ownership/termination obligations are stated in the family descriptions. This work adds no baseline Boolean proofs, source tests or example theorems. | Matches the requested phase |

## Definition 3. Exact constructed artifact

The current table has 887 exported Lean components and 35 Rust/backend
components: 922 physical definitions, 1,069,202 Boolean rows and 6,548,339 matrix
terms, with maximum tuple 52 words and rounded word axis 64. All named callees
resolve with their actual argument/result arities. Compilation leaves no
unimplemented arithmetic predicate in this concrete table.

The actual declared-profile inventory contains 149 bytes, partitioned into
26 arithmetic, 27 environment/account/copy, 80 stack/memory/control, 3 terminal,
5 log, 5 CALL/destruction and 3 other bytes; these are the exact sets in the
coverage table, computed from the current Lean profile.

The full native Lean export, built directly from the current registry, has
SHA256 `c7a8af038ef29f20055958ec68a3d8ec2563b0548d6031271a18f2e913a75b55`.
It is byte-for-byte equal to the reviewed development export. Its 922-row
cost CSV is exactly equal to [the committed catalogue](Concrete-costs.csv).
This verifies the actual documented construction path, not only a collection
of focused exports assembled during development.

The maintained whole-message API accepts:

- One identity message and one ordinary bytecode/storage message;
- Seven SHA/RIPEMD/BLAKE success/failure messages;
- Five root CREATE deployment/failure messages;
- Two nested CALL commit/rollback messages, including a public log event.

The sixteen complete witnesses total 3066 visits, 1,987,895 Boolean rows,
13,184,560 matrix terms, 104,009 witness words and 124 distinguished Keccak
permutations. These are measured construction/execution witnesses, not a
universal workload estimate or semantic proof. Malformed public claims,
private-input substitutions and missing actual components reject as detailed
in the family descriptions. No private resource endpoint is admitted at the
complete boundary.

## Definition 4. Review after implementation

The library is ready for the requested efficiency review. The [cost table](Concrete-costs.csv)
and [family map](Concrete-design.md#definition-6-component-family-map)
identify its physical distribution; complete call-tree costs are reported
separately. The [EXP maximum case](Concrete-exponentiation.md#definition-8-compiled-cost-and-remaining-efficiency-work)
is about 25.5 million Boolean rows and remains a major backend review item.
General memory growth, variable hash tails and cold-frame declarations retain
their explicit improvement markers. These are recorded implementation choices,
not hidden semantic operations or claims of final backend optimality.

After review, the next proof phase connects the frontend/exporter/backend,
individual implementations, ownership/lifetimes and complete message semantics.
The [whole-message refinement target](Concrete-message-witness.md#definition-6-refinement-target)
requires those proofs; passing the constructed executions does not establish
it. A selected compressed-context deployment also needs its commitment clients.
Those are subsequent work rather than missing bodies in this component-library
implementation milestone.
