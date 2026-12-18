# EXTCODECOPY in the word DSL

EXTCODECOPY (0x3C) has seven direct source bodies: warm/cold ×
empty/within/grow, plus one pooled pessimistic body. The
[implementation](https://github.com/morgana-gpt/zoltraak/blob/7180bee395acbe919ed36b1f9507acee38b4f5b3/ZoltraakEVM/ZkEvm/WordDsl/ExternalCodeCopy.lean#L403-L408)
uses the existing account, journal, memory and shared-copy protocols. No
existing source file, channel, hot-context field or chiplet was changed.

## Operands, charge and empty copies

The four stack operands are the full account-address word, RAM destination,
original-code source offset and byte count. A successful body proves
4 ≤ stack height ≤ 1024 and consumes all four positions. It authenticates
the complete address word before taking its low 160 bits. Transaction-local
warmth uses the actual transaction scope from frame field 0x102; account
metadata uses continuous block scope zero.

The integer price is accessCost + 3·ceil(count/32), where accessCost is 100
when warm and 2600 when cold. There is no extra three-gas opcode base.
The [price construction](https://github.com/morgana-gpt/zoltraak/blob/7180bee395acbe919ed36b1f9507acee38b4f5b3/ZoltraakEVM/ZkEvm/WordDsl/ExternalCodeCopy.lean#L41-L51)
uses integer Add64 operations, including the multiplication by three.
It pays this price immediately and, on growth, binds the immediately paid
memory expansion through a real `memory_expand` receipt.

An **empty copy** has a literal zero count authenticated at its actual stack
position. It still reads the target address, context and warmth. A cold
empty copy warms the target and appends a real kind-14 undo. It leaves the
RAM extent unchanged and reads neither destination/source operands nor
target metadata or target ROM. Its offsets can therefore be arbitrary
256-bit values. The executing code's own successor fetch remains necessary.

## Original code, bounds and shared completion

A **valid source prefix** is min(count, size−offset) when the complete
256-bit offset is below the target's original code size, and zero otherwise.
The [full-width clamp](https://github.com/morgana-gpt/zoltraak/blob/7180bee395acbe919ed36b1f9507acee38b4f5b3/ZoltraakEVM/ZkEvm/WordDsl/ExternalCodeCopy.lean#L53-L65)
uses the safe code end as its physical address when the entire request is
padding. The engine writes the valid prefix followed by zeros, preserving
RAM bytes outside the copied interval. Empty target code, offset = size,
and any nonzero high offset limb all work through this same rule.

The target's actual kind-16/key-2 metadata supplies its original code owner
and size. EXTCODECOPY does not use CALL's EIP-7702 redirection. Copying a
delegated account therefore copies the 23-byte indicator, rather than the
delegate's execution code. No balance, code-hash or lifecycle read is needed.

Nonempty success checks all high destination/count limbs and the complete
memory geometry. The pessimistic path quotes the full 256-bit operands;
low candidate pricing or geometry slices cannot authorize truncation.
The shared namespace-5 copy cursor and packed saved control retain the
whole-copy ticket. Real subjob and whole-copy completions join the existing
resume body before execution continues; no private completion is supplied.
Source namespace 5 and writable RAM namespace 0 remain distinct even if
their numeric owners coincide.

## One rare body

The **pessimistic body** handles a genuine current-opcode gas/stack/geometry
failure or an actually completed copy followed by an undefined fetched byte.
Its selectors are computed Booleans. Memory advice is bound to a real
`memory_quote` receipt. Every inactive resource tuple is wholly zero,
including its channel, namespace, owner, key, time and payload. Cached masks
share logical fields across tuples; strict-time conditions are gated.

A genuine failure keeps the incoming PC, height, paid extent and resource
values, clears gas and uses an explicit zero-byte copy completion. A
completed copy followed by an undefined byte keeps the actual stack, RAM,
warmth and undo effects; its real copy finishes before shared fault runs.
All defined successors reject this completed rare choice through the full
fork table, including STOP/EOF and defined-but-unmigrated opcodes.

## Layout and conditional proof checkpoint

These counts describe only each opcode body's frame and arithmetic images,
not its separately visited memory helper, copy engine or providers.

| Body | Primary words | Arithmetic image words |
| --- | ---: | ---: |
| empty warm | 40 | 75 |
| empty cold | 46 | 90 |
| within warm | 87 | 219 |
| within cold | 93 | 234 |
| grow warm | 88 | 225 |
| grow cold | 94 | 240 |
| pessimistic | 222 | 615 |

The rare body includes 122 field-multiplication calls, primarily for branch
selection and whole-tuple masks. The optimistic warm bodies carry none of
that journal-mask overhead. The cold optimistic append adds six primary
words and fifteen arithmetic image words. A single checked transaction-scope
slice avoids materializing irrelevant current-owner/static projections.
No proving-time claim follows from these static counts.

The [connected fixture](https://github.com/morgana-gpt/zoltraak/blob/c400e945df74e837531876147f1602502ddeb444/benchmarks/word-chiplets/external_code_copy_check.rs#L88-L151)
executes seventeen cases, all seven opcode bodies and eighty actual copy
engine visits. AccountDeclarations closes the account/warmth histories;
JournalDeclarations closes one head and five cold undo triples. Memory
helper calls, every copy cursor and completion/resume all close. A complete
131,032-byte proof accepts. Fifteen freshly generated false proofs reject,
including a forged quote, changed source/code bindings, invalid masks and
missing/changed completion. Twelve fresh native guards reject.

The retained boundary still includes exact account/warmth facts on channel
101, journal authorization 108, and initial/final control, stack, RAM,
context and code-ROM histories. The fixture does not prove code-hash/MPT
or state-root authentication, transaction admission, rollback or settlement.
Cold undo rows remain live at their final provider boundary. Full runtime,
source and proof hashes are in
[external-code-copy.metadata.json](../benchmarks/word-chiplets/external-code-copy.metadata.json),
with the exported layouts in
[external-code-copy-layouts.csv](../benchmarks/word-chiplets/external-code-copy-layouts.csv).
Retained proof, inputs and all 92 hash-checked runtime libraries are at
`/home/codex/work/evm-message-proof-artifacts/word-chiplets/external-code-copy-v1/`.
