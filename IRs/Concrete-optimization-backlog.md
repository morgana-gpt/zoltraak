# Concrete implementation optimization backlog

This page records design-review changes deferred to a later optimization pass.
Before starting the next pass, review every open item here alongside the
[measured efficiency review](Concrete-efficiency.md). Add later suggestions with
stable item IDs; retain completed entries with their implementation and measured
outcome. An open entry describes intended work, not current circuit behavior.

**High-priority review:** [OPT-002: hot-context size](#opt-002-hot-context-size-and-encoding).
Its transport cost recurs at every opcode step. Coordinate this review with
[OPT-001](#opt-001-zero-padded-execution-code), which may change the need to
carry the original code size on the hot path.

## OPT-001. Zero-padded execution code

**Status:** Implemented in the first optimization/finalization pass. The
[execution-padding description](Concrete-execution-padding.md) records the
declarations, fetch clients, invariants and measured costs.

**Decision:** Move instruction-fetch EOF handling into code preparation. Use
ordinary STOP bytes in a padded execution view, and remove repeated code-size
checks from sequential instruction fetch. Taken jumps still validate their
destination against the original code size and the JUMPDEST bitmap.

### Proposed representation

For original code C of byte length N, prepare an execution view E with
E[i] = C[i] for 0 ≤ i < N, and E[i] = 0 for N ≤ i ≤ N + 32. Declare enough
complete 32-byte words to cover these bytes, and enforce zero padding in the
unused part of the last original word as well as the added words. A single
appended STOP byte is insufficient.

The 33-byte tail covers PUSH32 at original position N − 1: its missing
immediate occupies N through N + 31, and its successor is fetched at N + 32.
All those positions must be zero. No new EOF opcode or dispatch component is
needed; zero is the existing STOP byte.

Keep N as the semantic code length. CODESIZE, code-copy source bounds,
account metadata, deployment limits/pricing and hashes use the original bytes
and length, not the physical padded extent. In particular, execution padding
must not enter code hashes or CREATE2 initcode hashes.

### Required control invariant

Every executing nonterminal opcode lies inside the original code. Sequential
successor fetches are at most N; PUSH successor fetches are at most N + 32.
Any successor-opcode fetch in the padded tail dispatches STOP and performs no
further instruction fetch.
Taken JUMP/JUMPI destinations must lie below N and identify an actual
instruction-start JUMPDEST. Child entry and cached CALL/CREATE continuations
must preserve the same invariant. Cover empty code and partial final words
explicitly when choosing their declaration/entry implementation.

With that invariant, sequential fetches can perform unconditional authenticated
reads of the execution view. The per-fetch PC < N comparison, byte mask and
EOF-dependent timestamp selection disappear. PUSH can obtain missing immediate
bytes from the zero padding instead of masking them by the original length.
Bounds for code-copy operations retain their original semantic role.

### Implementation scope and acceptance conditions

Review the [code scanner/declarations](https://github.com/morgana-gpt/zoltraak/blob/43c0eb6b0654cb987fcbd2bedf7059de9697756e/ZoltraakEVM/ZkEvm/Circuit/CodeLoading.lean#L133-L175),
[common sequential fetch](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L54-L110),
[PUSH bodies](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Push.lean#L15-L99),
and [jump validation](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Jump.lean#L12-L55).
Apply the representation consistently to every fetch client, initial dispatch,
cached continuation, code manifest and witness producer. Padding declarations
must close their actual resource histories without separate read/write service
components.

Compare complete costs, including added code-preparation/declaration work,
against the saved opcode rows, terms and witness words. Fixed code-port counts
do not disappear merely because fetch becomes unconditional. Record measured
results and update the catalogue and affected descriptions when implemented.
Preserve the existing shared handling of undefined original opcode bytes and
the original gas/PC/stack semantics.

### Implemented outcome

Sequential instruction fetch and PUSH read the authenticated zero-padded view.
Taken jumps retain original-length and JUMPDEST checks. The loader declares
the extra words inline; handle-zero empty entry retains its direct STOP path.
No component ID or resource channel was added. The isolated catalogue change
removes 19,221 Boolean rows, 127,821 terms and 292 witness words, including the
additional loader work. Actual padding histories and composed message closure
checks pass; the complete current catalogue is being regenerated separately.

The [inactive-interaction example](Concrete-inactive-interactions.md) now uses
a genuine source failure. Cancelling history pairs remain in use for that and
other conditional resource accesses; EOF no longer needs them.

## OPT-002. Hot-context size and encoding

**Status:** First packing slice implemented on the optimization branch. The
[physical encoding and measurements](Concrete-hot-control.md) cover compact
control ports and packed incoming witness fields. Remaining field-placement and
dispatch-width choices below stay open. **Priority: high.**

**Reason:** The execution-control payload is passed through every opcode step.
Unnecessary fields, oversized carriers and avoidable encoding work therefore
have a repeated cost across the whole execution. Audit the entire record;
do not treat the current layout as a required interface.

### Baseline and required review

The [current field table](https://github.com/morgana-gpt/zoltraak/blob/ab9d1906027323a73028b47c5edf5d61febecda2/IRs/Concrete-resources.md#L9-L47)
has ten 64-bit payload carriers plus a constant channel tag: 704 carrier bits
before backend padding. The
[tuple constructor](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L50-L52)
defines the current order.

For every field, record its meaning, producers/consumers, update frequency,
required value range, carrier width and reason to keep it hot. Compare keeping
it in hot control with deriving it, placing it in cold frame state, or using
an existing separate protocol. Include lookup, declaration and ownership costs;
removing a field must not merely replace it with a more expensive per-step read.

### Specific candidates from the review

- **Dispatch encoding:** 17 value bits are needed only because the shared-fault
  label is currently 65536. Ordinary labels occupy one byte. Review reserving
  256 for fault, allowing a 9-bit value encoding, or another compact encoding
  that preserves byte-only dispatch and shared rare-case handling. Changing
  the number alone does not shrink its current 64-bit carrier. Update all
  producers, consumers and cached-label tests, including the current bit-16
  tests in [CALL entry](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L43-L53)
  and [frame return](https://github.com/morgana-gpt/zoltraak/blob/ab9d1906027323a73028b47c5edf5d61febecda2/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L53-L58).
- **Packing — implemented:** Gas, stack height and paid memory extent share
  one 32 + 11 + 21 = 64-bit carrier. The control tuple shrinks from eleven to
  nine words; the same source export uses 320 fewer review witness words,
  11,515 fewer Boolean rows and 17,005 fewer Boolean terms. Mixed CALL/native
  request ports are included. Other protocols still set the global bus width.
  See the [encoding and composed replay evidence](Concrete-hot-control.md).
- **Code size:** Reassess its hot placement after
  [zero-padded execution code](#opt-001-zero-padded-execution-code) removes
  per-fetch bounds checks. Preserve the original length for semantic consumers
  such as CODESIZE, code copying, hashes and deployment rules.
- **Frame and code handles:** Review their representation and transport cost
  while preserving their distinct roles: fresh mutable invocation resources
  and potentially shared immutable code. Compare any alias or lookup strategy
  against carrying the code handle directly; do not require a distinct code
  catalogue for every frame.
- **Other identifiers and clocks:** Justify widths from actual bounds before
  narrowing. The gas ceiling alone does not bound arbitrary initial clock
  offsets, helper resource timelines or a shared allocation counter across runs.

### Acceptance conditions

Produce a justified field/width/placement table and compare actual compiled
costs before and after: hot tuple words, witness words, Boolean rows/terms,
permutation transport and visit-weighted execution cost. Account for backend
tuple padding and packing/unpacking work; fewer nominal value bits alone are
not evidence of a smaller physical transport cost.

Apply a chosen layout consistently to opcode bodies, entry/exit producers,
saved continuations, frame resumption, resource services and witness producers.
Preserve exact control matching, gas/stack/memory bounds, timestamp ordering,
overflow handling, shared code and the distinction between opcode labels and
physical component IDs. Record measured outcomes here when implemented.

## OPT-003. Shared scratch declarations and fewer batch sizes

**Status:** Implemented in the first optimization/finalization pass. The
[shared declaration protocol](Concrete-declarations.md) documents the current
constructors and executable witness interface.

**Decision:** Share the namespace as a checked input instead of registering
separate scratch declaration components for RAM (0), stack (3), cold frame
fields (4) and log metadata (21). Prefer one shared anchor and batch sizes
16, 8 and 1. The eight-key tail is a measured refinement of the initial
16/1 plan. This replaces the four former nine-component families with four
shared components and concentrates visits on fewer matrices for batch-R1CS.

### Baseline and proposed construction

The [current declarations](https://github.com/morgana-gpt/zoltraak/blob/6ae3c19c5a2d50c725903a75e65fd6f3794143eb/ZoltraakEVM/ZkEvm/Circuit/Declarations.lean#L10-L58)
specialize the namespace in their control and memory-history tuples; the local
key-order, limit and timestamp arithmetic is the same across those namespaces.
Each baseline family has one anchor and batch sizes 1 through 8. The
[measured costs](https://github.com/morgana-gpt/zoltraak/blob/6ae3c19c5a2d50c725903a75e65fd6f3794143eb/IRs/Concrete-components.csv#L106-L113)
are 507 Boolean rows for one key and 2,327 for eight.

Carry the same namespace input through the allocation demand, declaration
cursor and every memory-history tuple. Restrict the shared scratch bodies to
the supported scratch namespaces. Preserve owner, limit and final-clock
binding, strictly increasing keys across batches, zero initial values, exact
final-history closure and overflow checks. Sparse declared keys remain valid.
Immutable node buffers and coupled journal declarations have different
initialization or grouping invariants; assess those separately.

### Batch-size choice and acceptance conditions

The initial plan used only sizes 16 and 1: N = 16q + r declared keys used q large-batch visits,
r singleton visits and one anchor, where 0 ≤ r < 16. This gives at most
15 singleton tail visits. Measure that overhead for short resources alongside
the larger batch's amortization and increased witness/port count.

Power-of-two batch sizes 1, 2, 4, 8 and 16 are an optional alternative: they
decompose the remainder with fewer visits but add component IDs and distribute
visits across more matrices. The pass started with 16/1; measurements justified
adding eight for tails. Two and four remain unregistered.

Compare actual compiled rows, matrix terms, witness words, permutation traffic,
physical component IDs and visits per matrix. Include complete declaration
costs for representative small and large resources, rather than only full
batches. Update all factories, name-based callers, witness producers, catalogue
views and affected descriptions together. Record the measured outcome here
when implemented.

### Implemented outcome

The four scratch namespace families share one anchor and batch sizes 16, 8
and 1: four IDs instead of 36. Channel 107 carries the scratch cursor;
immutable node declarations retain channel 4. The anchor checks namespace
membership once, while strict cursor progress excludes disconnected cycles.

Direct strict comparisons replace limit-minus-one and repeated key-plus-one
arithmetic. The selected family measures 5,139 Boolean rows and 34,391 matrix
terms, versus 45,344 rows and 321,648 terms previously. Its anchor costs 78
rows, a singleton 257, an eight-key batch 1,622 and a sixteen-key batch 3,182.
The largest body retains 151 witness words and seventeen sends/receives;
tuple width remains nine words. Full 64-bit keys, limits and timestamps are
preserved; no gas-based timestamp or owner-width assumption was introduced.

The initial 16/1 family used three IDs and 23,420 terms. The measured
refinement adds one ID and 10,971 terms, and greedily chooses 16, then 8,
then 1. It saves 434 rows, 1,309 terms, 98 tuple words and seven visits for
each tail containing eight or more keys, without changing full sixteen-key
batches. No other power-of-two bodies were added.

For fifteen keys the initial 16/1 choice cost 3,933 rows and 500 unpadded
words, versus the old 4,394 and 318: rows + λ·portWords favored it only below
λ ≈ 2.533. The selected 16/8/1 choice costs 3,499 rows and 402 words, raising
that threshold to about 10.655. For sixteen keys, both selected measures
improve over the baseline: 3,260 rows and 322 words versus 4,654 and 336.
The [declaration review](Concrete-declarations.md#measured-cost-and-batching)
retains the initial-plan comparison and visit-weighted results for 42
resources, including the remaining short-tail transport regression.

The maintained Rust witness coordinator generates actual declaration frames,
checks their local equations and closes their exact demand/history boundary.
All four namespaces use the same checked protocol. Immutable node and coupled
journal declarations retain their specialized protocols.

## OPT-004. Input-only witness replay and transposed production

**Status:** Profiling candidate, following the request to integrate v-spark.
The existing whole-message measurements begin from saved witness frames; they
do not establish the cost of producing those frames from execution.

First measure witness generation, packing/transposition and proving separately
with the updated backend. If generation or retained frame memory is significant,
record component arguments and the RAM values/timestamps actually read, together
with advice or choices that cannot be reconstructed. Replay deterministic
intermediates instead of retaining every component's full witness frame.

Treat direct transposed production as a separate comparison. Once visit counts
and tile layout are known, replay into disjoint component columns or final
commitment-buffer ranges. Keep each input associated with its component and
invocation; preserve native inputs/outputs/midpoints, exact call/resource events,
canonical order and the commitment barrier. A count pass followed by replay may
save allocation and transposition at the cost of recomputation.

Compare end-to-end time, generation/packing time, live and written words, peak
memory and buffer stalls. Keep the same public claim, key and proof parameters.
Do not implement this storage/scheduling rewrite solely from proof-stage timing.

## OPT-005. Remove fixed prover overhead before assessing workload performance

**Status:** Included in the optimization scope after the review of the
fourteen-second, 14,749-execution-gas benchmark. Keep program optimizations
and focused prover fixes independently reviewable.

The [inactive-source folding identity](Prover-inactive-components.md) is
implemented. Authenticated zero-visit components contribute no source-round
polynomial; their matrix values are reconstructed exactly for component
interpolation. Both retained message proofs remain byte-identical. Contraction
falls from about 9.62 seconds to 1.42/1.37 seconds in these samples.

The separate sparse-support constructor/cache change is being measured. It
must compile and validate the authoritative graph before normalizing the same
consumed sparse input into a private prover cache. Graph-authored/deserialized
keys retain graph expansion as their fallback. Keep graph/key construction,
support preparation, cold/warm proving and witness generation visible as
separate stages; moving work outside the prove timer is not its elimination.

The [population report](Concrete-load-balance.md) and
[workload snapshot](Concrete-finalization-pass.md) define the retained small
cases. Larger workload measurements should report opcode/resource distribution
and executed gas, rather than infer a gas rate from the admission allowance.
