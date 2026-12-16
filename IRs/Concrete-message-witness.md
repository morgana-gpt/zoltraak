# Complete admitted-message witness boundary

## Definition 1. Message claim

A **message claim** fixes one [literal admitted message](Concrete-admitted-message.md),
its before/after account roots, its incoming/outgoing global allocator values,
and its independently supplied [public claims](Concrete-root-public.md).
The before root follows transaction admission and its nonce/authorization/warm-set
prelude. Message value effects, execution, rollback and account cleanup lie
between the two roots. Transaction fees and prelude validation retain their
enclosing interface.

The Rust type `MessageClaim` has these fields:

| Field | Meaning |
|---|---|
| `admission` | Complete `AdmittedMessage`, including literal input bytes and environment/history/warm-set values |
| `old_root`, `new_root` | Four 64-bit limbs of each account-root digest, least significant first |
| `initial_next_owner`, `final_next_owner` | Global fresh-owner allocator endpoints |
| `expected` | `PublicClaims`: fixed summary and ordered committed events |

The input byte count, ORIGIN, blob count and public auxiliary packets are
computed by the existing admitted-message normalizer from that same literal
object. The caller cannot add an arbitrary external packet list to the claim.
A compressed context instead requires its own commitment-opening interface;
these literal facts are the selected admission interface here.

## Definition 2. Component frames

A **component frame** supplies one witness for a [component visit](Concrete-design.md#definition-1-component-visit-and-execution).
`MessageWitness.frames` has one vector per physical component in the compiled
catalogue's order; each vector contains that component's frames. The caller
combines actual frames returned by component kernels and the maintained
copy/hash/native/trie/context/EXP coordinators. Combining frames does not
admit their private intermediate boundaries.

The source table and frame order must agree. The validator checks the number
of component vectors, every frame width, every local Boolean/native equation
and each distinguished Keccak-f execution. The supplied compiled component
library is the program being checked; validation is not a semantic certificate
for an arbitrary replacement table.

## Definition 3. Exact public boundary

The claim produces only these input packets:

- Message authorization (channel flag 89) and environment (channel flag 90);
- Normalized literal auxiliary facts (channel flag 101);
- Root claim (channel flag 100) containing run, generation and both root digests;
- The incoming global allocator (channel flag 27).

The only output packets are expected summary (channel flag 95), expected committed events (channel flag 96)
and the outgoing allocator (channel flag 27). Root/frame results, raw memory/KV histories,
code manifests, journal endpoints, work obligations, helper receipts and
private continuation packets are internal and must all close.

Let S be the multiset of actual sends, R the multiset of actual receives,
I the normalized input boundary and O the fixed output boundary. After
zero padding tuples to the common word width, validation requires
S+I=R+O with multiplicity. This is the complete permutation boundary,
not a check that selected messages or selected component names appear.

The implementation uses the existing public-claim shape checks: canonical
status/gas, exact event count/order, 160-bit event addresses, at most four
topics and zero unused topics. Local matrix or complete-boundary failures
reject. No private packet can be supplied as an extra initial assumption.

## Definition 4. Maintained API and command

[`message_witness`](../src/programs/evm/message_witness.rs) exposes:

- `validate(program,names,claim,frames)` for an already assembled witness;
- `validate_json(program,names,json)` for `MessageWitness` JSON;
- Report serialization through `report_json`.

Run from the repository root:

```sh
cargo run --locked --manifest-path tools/evm-components/Cargo.toml -- \
  ZoltraakEVM/.lake/evm-circuits.json message-witness message-witness.json
```

The JSON object contains `claim` and `frames`, with the fields in
[Definition 1](#definition-1-message-claim) and [Definition 2](#definition-2-component-frames).
The report includes both exact public boundaries, visits by component,
Boolean rows/terms, witness words, native rows and distinguished Keccak
permutations. Counts include every actual helper visit. This API adds no
matrix, component ID, channel flag, arithmetic oracle or new IR.

## Definition 5. Native full export and execution evidence

This section records the earlier full-export audit, before hot-control packing.
The [current compiler measurements and composed replays](Concrete-hot-control.md)
use the compact physical encoding; the CSVs have been refreshed accordingly.

The documented native Lean build/export path was executed from that
registry. Its 887 exported Lean definitions compile with 35 Rust definitions
into 922 physical components. The fresh source is byte-for-byte identical to
the reviewed development catalogue: SHA256
`c7a8af038ef29f20055958ec68a3d8ec2563b0548d6031271a18f2e913a75b55`.
Its generated cost CSV matched the then-published per-component table:
1,069,202 Boolean rows, 6,548,339 terms, maximum tuple 52 words.

One local full native export took 618.85 seconds and 4,337,016 KiB peak memory.
These are one-run construction measurements, not per-message execution costs.
The generated source and backend compilation are reused across executions.

The maintained boundary API accepts sixteen actual complete witnesses:

- One [identity message](Concrete-root-auxiliary.md#definition-6-complete-literal-context-composition);
- One [ordinary bytecode/storage message](Concrete-root-auxiliary.md#definition-7-complete-bytecode-and-storage-composition);
- The seven [SHA/RIPEMD/BLAKE root messages](Concrete-root-native-assembly.md),
  including actual value-transfer rollback on native failure;
- Five [root CREATE messages](Concrete-root-create-assembly.md), covering
  deployment, REVERT, fault, deposit failure and forbidden runtime prefix;
- Two [nested CALL messages](Concrete-nested-call-assembly.md), covering
  storage/log commit and actual child rollback.

Together these have 3066 visits, 1,987,895 Boolean rows, 13,184,560 terms and 124
Keccak permutations. The five CREATE cases also reject 35 typed public
mutations; the two nested CALL cases reject 38 public/private frame mutations.
The CLI accepts the 238-visit SHA message using the same fresh native export. Sixteen malformed whole-message jobs reject: changed
roots, literal input, caller/generation, gas/digest or allocator endpoints;
a private-boundary injection; missing state/summary/compression components;
duplicated message entry; wrong component count or frame width. Missing pure
compression visits fail the full receipt boundary, not a host hash predicate.

Temporary reproduction artifacts use `/tmp/evm-parent-message-witness-` for
the jobs, actual runner, execution report and CLI example. No source tests,
example theorems or baseline Boolean proofs are introduced.

## Definition 6. Refinement target

Given the individual component refinements, resource ownership/lifetime
invariants and exporter/backend refinement, a witness accepted at this
boundary should implement the admitted-message execution and its claimed
roots, gas, output and committed events. Distinct accepted answers should
imply an actual collision in the selected Keccak authentication interface.
Those are the deferred whole-system theorems. This boundary check executes
the present finite library and its complete public interface; it does not
supply those semantic proofs.
