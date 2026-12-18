# Actual transaction-0 execution up to its first CALL

The existing source kernels now reproduce 65 consecutive actual opcode steps
of transaction 0, including the first three memory expansions. Generated
control/gas transitions and live stack values match the full trace. The first
six input vectors still exactly match the independent entry vectors.

The gatherer forward-evaluates `memory_grow_one` only after all arguments are
known from actual control/resources. Its raw callee directory checks the
complete call closure for absence of resource ports and matching arities.
The actual pure kernel computes and locally validates each reply; exact affine
result bindings then complete the opcode inputs. These preliminary frames are
discarded. Only the actual opcode execution records its nested helper visits.

At sequences 41, 44 and 47, the helper returns remaining gas / paid words
126,669 / 1, 126,657 / 2 and 126,646 / 3. Initial RAM words come from the existing
scratch coordinator under the actual owned frame demand and index bound.
Missing RAM never acquires a free zero value. Final provider timestamps are
regenerated and the complete retained recipe reproduces identical body frames.

Generation reaches the first actual CALL: sequence 65, host PC 3,243,
opcode 0xf1. It stops before that opcode's preparation, child execution and
return; no synthetic halt replaces the call. The next work is the existing
owned CALL/frame scheduler and actual account/code/trie input bindings.

The open fragment contains 866 component visits across 47 active definitions,
including the actual code/root prelude, and 32 distinct residual packet rows.
It is not a complete MessageClaim, transaction proof or block occupancy
measurement. Account-trie authentication, journal/return/root closure and the
remaining execution remain unfinished.

One attached driver compile/generation gate passed with four workers and a
24 GiB cap; session 67177 exited with code 0 and was reaped. No proof, backend
rebuild or timing benchmark ran. The core remains
`40975fb1eab0be883f924073c25b926482462bd1`; driver integration source is
`9059b82d3a8f0ea08543a1cd43c9071393967722`.

[Summary and actual helper replies](summary.json) and [exact provenance](manifest.json)
pin inputs, source and artifacts. Reproduce at the recorded source commit
using `tx0_prefix_run.py`. Full frames, recipes and audits remain outside Git
in `/home/codex/work/evm-message-proof-artifacts/block-path/tx0-entry-v3`.
