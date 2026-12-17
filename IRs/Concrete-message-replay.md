# Executing a complete message witness recipe

## Definition 1. Message plan

A **message plan** supplies an independently stated
[admitted-message claim](Concrete-admitted-message.md), followed by explicit
kernel and resource-coordinator invocations. It chooses conformations and advice
for a witness. It is a recipe executor, not a general EVM interpreter or a
signed-transaction admission implementation.

Each plan step contains an `operation` and an optional `replacement_key`.
Operations are `kernel`, `copy`, `scratch_declarations`, `hash`, `root_public`,
`trie_accounts` and `root_auxiliary`. A kernel operation names the physical component and supplies
its logical kernel inputs. Coordinator operations contain the same typed `job`
accepted by their individual command-line entry points.

A later step with the same replacement key replaces the earlier step's frames.
This lets a producer finalize a code declaration's closing timestamps after
assembling the actual accesses. A missing replacement key appends a fresh piece.
Every generated piece must satisfy its local equations, including superseded
pieces. Only retained frames contribute to the final execution.

## Definition 2. Acceptance of the generated witness

The recipe executor regenerates physical frames against the supplied compiled
table. It does not import frames from an earlier program key or assume physical
word indices survive a layout change. It then checks every local relation and
the exact global tuple balance against the claim's typed initial and final
boundaries. Unfinished memory, KV, allocator or protocol messages are rejected.

The claim binds the admitted input/environment, old and new state roots, initial
and final allocation counters, output status/gas/hash and ordered public events.
Those values are not inferred from generated ports. Acceptance is relative to
the compiled component table; it does not prove that an arbitrary replacement
library implements EVM semantics.

## Running the maintained tool

Build `tools/evm-components`, then invoke its `replay-message` command with the
Lean circuit export, a plan path and an output witness path. Additional
plan/witness path pairs reuse the same compiled table. The command writes each
accepted typed witness and prints its visit, witness-word, port-word and equation
counts. Port words sum both tuple sides before backend zero-padding; they expose
the transport term in the optimization objective separately from local rows.

This command checks executable relations and complete message closure. It does
not create a WHIR/RCS backend proof. Backend proving and final verification are
separate operations and must be measured before reporting transaction proving
performance. Keep exports and generated witnesses on disk; they are build/run
artifacts and do not belong in source commits.
