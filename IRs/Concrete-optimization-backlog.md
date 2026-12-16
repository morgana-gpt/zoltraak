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

**Status:** Deferred to the next optimization pass. Do not implement during the
current documentation/design review.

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
[common sequential fetch](https://github.com/morgana-gpt/zoltraak/blob/43c0eb6b0654cb987fcbd2bedf7059de9697756e/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L54-L110),
[PUSH bodies](https://github.com/morgana-gpt/zoltraak/blob/43c0eb6b0654cb987fcbd2bedf7059de9697756e/ZoltraakEVM/ZkEvm/Circuit/Push.lean#L15-L99),
and [jump validation](https://github.com/morgana-gpt/zoltraak/blob/43c0eb6b0654cb987fcbd2bedf7059de9697756e/ZoltraakEVM/ZkEvm/Circuit/Jump.lean#L12-L55).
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

### Current behavior

This change is not implemented. The
[inactive EOF-fetch example](Concrete-inactive-interactions.md) documents the
current per-fetch bounds check and cancelling code-history pair. That mechanism
remains useful for other conditional resource accesses after this optimization.

## OPT-002. Hot-context size and encoding

**Status:** Deferred to the next optimization pass. **Priority: high.** Record
and review the design now; do not change the implementation during this review.

**Reason:** The execution-control payload is passed through every opcode step.
Unnecessary fields, oversized carriers and avoidable encoding work therefore
have a repeated cost across the whole execution. Audit the entire record;
do not treat the current layout as a required interface.

### Baseline and required review

The [current field table](https://github.com/morgana-gpt/zoltraak/blob/ab9d1906027323a73028b47c5edf5d61febecda2/IRs/Concrete-resources.md#L9-L47)
has ten 64-bit payload carriers plus a constant channel tag: 704 carrier bits
before backend padding. The
[tuple constructor](https://github.com/morgana-gpt/zoltraak/blob/ab9d1906027323a73028b47c5edf5d61febecda2/ZoltraakEVM/ZkEvm/Circuit/Components.lean#L50-L52)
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
  tests in [CALL entry](https://github.com/morgana-gpt/zoltraak/blob/ab9d1906027323a73028b47c5edf5d61febecda2/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L43-L53)
  and [frame return](https://github.com/morgana-gpt/zoltraak/blob/ab9d1906027323a73028b47c5edf5d61febecda2/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L53-L58).
- **Packing:** Gas, stack height and paid memory extent have value widths
  32 + 11 + 21 = 64 bits. Review packing these three into one carrier, including
  extraction, updates, range checks and exclusion of cross-field carries.
  This is a candidate, not a selected layout.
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
