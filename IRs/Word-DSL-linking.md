# Linking word-DSL resource tuples and helper calls

This layer sits below the [word DSL](Word-DSL.md) and above its shared permutation and committed-word proof. A linked program checks the local chiplet relations of every declared source visit and matches its resource tuples and helper-call receipts. It introduces no read/write execution component. RAM, rollback, frame lifetimes and transaction authentication still require their own source relations and boundary conditions.

## Definition 1. Resource tuple

A **resource tuple** is one source `sends` or `receives` array of affine word expressions. All its coordinates are preserved, including its channel identifier and any timestamp. Every declared tuple occurs once on every visit to that source. An all-zero tuple is a real tuple; it does not disable a port.

A resource schema has one fixed arity. The linker uses that arity, in the range 1 through 1,024, as its schema identifier. The permutation encoding includes both the schema identifier and the exact arity before the tuple payload. Two resource tuples of different lengths cannot match by adding a zero suffix. Resource channel meanings remain in the source tuple; the linker does not infer a store protocol from a channel number.

## Definition 2. Callable and conformation

A **callable** is a named helper relation with an explicit logical argument projection and a result projection. A source implements a callable by declaring `callable = some { name, arguments }` and `returns`. Source inputs and instruction results may both appear in those projections. Physical advice and compiler-owned implementation words are not implicitly arguments. [Lean callable/source declaration](https://github.com/morgana-gpt/zoltraak/blob/442d7761241e93eb90d8d7f5e613bb7a9f7bec68/ZoltraakEVM/ZkEvm/WordDsl.lean#L127-L146).

A **conformation** is one source implementation of that callable. Several conformations may have the same callable name while keeping distinct source names, input layouts and local arithmetic. They must agree on both argument count and result count. A source with no callable declaration receives no helper-call receipt merely because it has physical inputs or return metadata. A zero-argument callable is declared explicitly, rather than confused with an absent declaration.

`compile_library` resolves call targets using callable names. It rejects conflicting conformation arities and a callable claimed by both a local source and the external signature directory. An external signature is useful while authoring an incomplete library; it supplies no private implementation to the executable linker.

## Definition 3. Call receipt

A **call receipt** contains the logical arguments followed by the returned results. Each source call sends one receipt for its target callable. Every visit to a callable conformation receives one receipt using that conformation's own argument and result projections. Both directions use the same schema for that callable.

The linker assigns callable schemas in sorted callable-name order, with the high identifier bit set. Resource schemas occupy the disjoint low-identifier range. A resource tuple cannot pretend to be a call receipt. The callable schema fixes the argument/result split as well as their combined length. Source calls never acquire arguments by taking every physical input of a callee. [Receipt construction](https://github.com/morgana-gpt/zoltraak/blob/442d7761241e93eb90d8d7f5e613bb7a9f7bec68/src/dsl/word/link.rs#L140-L190).

Different conformations therefore pool under the same helper-call interface without requiring identical physical frames. Repeated equal calls may match interchangeable conformation visits. This is appropriate for pure helper relations whose individual implementation obligations are satisfied; it is not a proof that arbitrary conformations implement one deterministic function.

## Definition 4. Statement boundary

A **statement boundary** contains verifier-supplied resource sends, resource receives and public calls. A public call fixes a callable name, argument vector and expected result vector. It sends the same receipt that a private caller would send. These values are statement data, not private producers invented to satisfy unmatched resource accesses. [Boundary types](https://github.com/morgana-gpt/zoltraak/blob/442d7761241e93eb90d8d7f5e613bb7a9f7bec68/src/dsl/word/link.rs#L31-L55).

The linker rejects a call without a local callable implementation, even when that implementation has zero declared visits or an external signature was supplied to the frontend. Distinguished accelerators will need authenticated adapters before they can serve as private callees. Merely declaring their signatures cannot establish their outputs.

The statement boundary, source tuple templates, callable schemas and visit counts enter the containing program key before the primary commitment and tuple-compression challenges. A proof for one boundary is not accepted for another boundary.

## Definition 5. Linked constraint

Let Rᵢ(w) be the local chiplet relation of source i on physical frame w. Let S and T be the multisets of all resource tuples and call receipts sent and received across the declared visits, including the statement boundary. The linked constraint is:

∀i,v, Rᵢ(wᵢᵥ), and S = T within each typed schema.

The lowering preserves the source frames and visit counts. It adds affine tuple images and two shared permutation side tables. It does not allocate a component for each resource access. Full-extension compression challenges are sampled after the primary commitment; both word coordinates of every compressed tuple are authenticated through the same final opening as arithmetic.

The executable API is [dsl::word::link::program(sources, counts, boundary)](https://github.com/morgana-gpt/zoltraak/blob/442d7761241e93eb90d8d7f5e613bb7a9f7bec68/src/dsl/word/link.rs#L73-L139). It returns the existing `WordProgram` with its permutation plan attached. The plan uses the same word matrix, fused secondary gathering, product-tree argument and shared WHIR opening as the arithmetic backend.

## Obligations beyond tuple matching

The following are separate correctness obligations, not theorems already established by this linker:

1. Each conformation implements its specified helper relation with the stated arguments and results. For a deterministic helper F, admitted executions must return F(arguments), under the assumptions on its nested calls.
2. Nested helper implementations justify those assumptions without circular reasoning. Recursive helpers need an appropriate well-founded implementation argument; finite multiset equality alone does not prove termination or rooted reachability.
3. Store, journal, frame and declaration components enforce the intended resource protocols. Matching histories alone does not establish uniqueness of declarations, correct rollback or storage authentication.
4. Transaction boundaries and distinguished accelerator results are authenticated by their actual higher-level or cryptographic protocols.

The complete prover/verifier checks establish the stated linked constraint, subject to the reductions' cryptographic soundness obligations. Formal Lean proofs and full EVM equivalence remain outside this implementation pass.

## Integration evidence

The sponge design reserves resource channel 117 for the ten-word
`PendingSha3` record and channel 118 for the 33-word big-endian sponge
cursor. These are protocol identifiers, separate from arithmetic chiplet
identifiers. The existing request channel 32, little-endian cursor channel
33 and digest-completion channel 34 keep their meanings. The new cursor
prevents little-endian and big-endian state histories from matching under
one untyped payload. These reservations are specified by the
[big-endian design review](Word-DSL-keccak-big-endian-review.md); their
source implementations are still in progress.

The direct opcode integration executes three ADD sources followed by STOP. It starts with stack [1,2,3,4] and gas 100, and finishes with active stack [10] and gas 91. Intermediate control messages and timestamped stack/code histories match internally. Only six initial and six final resource tuples are public. A regenerated, locally valid ADD with a different input is rejected by resource matching; changed final state and a missing step are also rejected.

A separate helper integration uses two ADD conformations with different private-advice layouts behind one explicit two-argument/one-result callable. Its root receipts bind both arguments and claimed sums. Varying unused private advice is accepted, while changing a locally valid callee's arguments, claiming a wrong result, omitting a helper visit or relying on an unimplemented external signature is rejected. These small integrations validate the linker boundary; they are not whole-transaction benchmarks.
