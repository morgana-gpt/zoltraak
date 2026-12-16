# Concrete implementation optimization backlog

This page records design-review changes deferred to a later optimization pass.
Before starting the next pass, review every open item here alongside the
[measured efficiency review](Concrete-efficiency.md). Add later suggestions with
stable item IDs; retain completed entries with their implementation and measured
outcome. An open entry describes intended work, not current circuit behavior.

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
