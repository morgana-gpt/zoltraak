# Actual transaction-0 execution through 41 opcode steps

The source input gatherer now drives 41 consecutive actual opcode steps of
transaction 0. Every generated gas/control transition and live stack word
matches the full trace. Its first six input vectors also equal the independent
vectors from the [previous executable checkpoint](../tx0-entry-v1/README.md).
Literal calldata, fresh stack slots and the cold RETURNDATASIZE field come
from existing declaration components and the actual admission, with no lookup
default for missing data.

The gatherer derives raw inputs from the original source control/resource port
expressions and exact current resource rows. The actual kernel then computes
outputs and passes local checks before the ledger changes. The resulting
837 component visits across 41 active definitions include the unchanged
16,660-byte code/root prelude. Provider recipes are regenerated with their
final timestamps, and a replay reproduces identical opcode body frames.

Generation stops before sequence 41: MSTORE at host PC 3,194. The ordinary
variant needs initial frame RAM word 0; the expansion variant also needs the
result of the existing pure `memory_grow_one` helper. These are witness-input
plumbing gaps. MSTORE and its checked helper already exist in the component
library. No out-of-range input or unowned zero row was supplied to continue.

This is an **open fragment**, with 33 distinct remaining packet rows and no
complete MessageClaim, account-trie authentication, transaction proof or block
occupancy claim. The helper/gatherer extension and RAM declaration provider
must run before execution can continue toward the first CALL boundary.

One attached driver compile/generation gate passed under the unchanged
`40975fb1eab0be883f924073c25b926482462bd1` core runtime, with four workers and
a 24 GiB cap. Session 98460 exited with code 0 and was reaped. No proof or
timing benchmark ran. [Summary and stop diagnostics](summary.json) and
[exact source/input/runtime provenance](manifest.json) pin the artifacts.
Full frames, recipes and audits remain outside Git in
`/home/codex/work/evm-message-proof-artifacts/block-path/tx0-entry-v2`.
