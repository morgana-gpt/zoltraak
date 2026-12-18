# Copy packing and declaration-loop review

This is a source audit. The three terminal cleanups below are implemented and validated. The
declaration section is a typed-provider design review; immutable-input and
code authentication remain separate from the implemented journal provider.

The level is the direct word-DSL source and its committed primary/image
layout, before the fixed chiplets run their proofs. A primary word is one
64-bit K word. A resource cell contains one EVM word, stored as four K words.
Declaration batches below count resource rows; one journal row contains
three resource cells.

## Terminal frames with unnecessary carriers

The full-word completion body only needs to establish that the cursor has
no remaining words and to emit its ticket/clock completion. Its current
source separately carries namespace, byte offset, target index, remaining
count and direction, then repacks them into the cursor. It can instead
consume that same packed word directly. Range 51 checks its high padding;
an AND with bits 29–49 checks zero remaining words; the 59-bit source-index
bound is retained. The other field widths follow from those exact bit
positions. This preserves the incoming tuple, including every opaque field.
[Current full completion](https://github.com/morgana-gpt/zoltraak/blob/a45997670684214b5a1ad7098d9300259a49445c/ZoltraakEVM/ZkEvm/WordDsl/CopyResources.lean#L139-L153).

The byte-range and zero-fill completion bodies can place literal zero in
their known-zero remaining/valid coordinates. Carrying an input only to
assert that it equals zero is unnecessary here. A malformed nonzero cursor
will fail the mandatory resource-tuple match; no tuple coordinate is
dropped. Clock/ticket guards belong to the join and remain unchanged.
[Byte completion](https://github.com/morgana-gpt/zoltraak/blob/a45997670684214b5a1ad7098d9300259a49445c/ZoltraakEVM/ZkEvm/WordDsl/CopyResources.lean#L375-L387),
[zero completion](https://github.com/morgana-gpt/zoltraak/blob/a45997670684214b5a1ad7098d9300259a49445c/ZoltraakEVM/ZkEvm/WordDsl/CopyResources.lean#L410-L417).

| Body | Compiled primary words before | Compiled after | Arithmetic images before | Compiled after |
| --- | ---: | ---: | ---: | ---: |
| Full-word done | 11 | 7 | 18 | 9 |
| Byte-range done | 11 | 9 | 6 | 0 |
| Zero-fill done | 6 | 5 | 3 | 0 |

These are terminal-frame changes. They add no source conformations or
chiplets and do not alter the full-word inner loop. Before/after layouts are retained separately. A valid three-terminal
proof accepts; four fresh proofs with nonzero remaining/valid cursor
coordinates reject. Existing connected engine jobs and all 53 copy-opcode
jobs still pass after this change. No proving-time improvement is claimed.

## Carriers that should remain for now

The full-word loop's complete index step and its bounded outgoing index
are not interchangeable. The final step may wrap, while a nonfinal step
must remain in range. Dropping the bounded image or its conditional check
could corrupt adjacent packed cursor fields. Eliminating the distinction
requires a new, explicitly checked terminal protocol; it is not free
constant propagation.

Owners, source addresses and timestamps remain 64-bit values. Code/input
source indices retain their 59-bit domain. Smaller EVM-specific limits may
be derivable from future transaction/input admission, but the present
generic slice contracts do not supply those bounds. RAM target indices and
counts already use their justified 21/26-bit domains.

Intermediate integer sums and field products cannot generally disappear
from the committed source frame: later chiplet ports must reference them
through the linear map. A derived carrier can be removed when it is a
constant or an actual field-affine view, or when a separately proved fused
chiplet replaces the dependency. Calling it an auxiliary does not make a
quadratic dependency linear.

## Reusing one/sixteen-row declaration construction

The scratch provider already has an anchor and one/sixteen-row batches.
Each row checks increasing unique keys, an exclusive key limit, and a final
timestamp bound, then supplies the initial history and consumes the final
history. Its namespace admission is specifically zero-initialized RAM,
stack, cold-frame and log metadata.
[Scratch source](https://github.com/morgana-gpt/zoltraak/blob/d07048385b3717317117999a68dd718829bebd66/ZoltraakEVM/ZkEvm/WordDsl/ResourceDeclarations.lean#L1-L91).

The reusable part should be a Lean source-construction helper for those
three row checks, sorted cursor progress and batch sizes 16/1. Each provider
keeps its own fixed row semantics, anchor authorization and owned cursor.
This does not require a new unrestricted declaration component or runtime
permission flag. The existing word chiplets already batch arithmetic
across these source families.

| Provider | Row data | Initial history | Final history | Required authorization |
| --- | --- | --- | --- | --- |
| Scratch | key, last time, final word | Zero | Promised final word | Scratch allocation demand and admitted namespace |
| Immutable input | key, last time, four data limbs | Authenticated EVM word | The same word | Exact input-view fact, including boundary padding |
| Code execution view | key, last times, raw/bitmap data | Certified execution word and bitmap | The same readonly values | Code scan plus actual source/hash/manifest binding |
| Journal | one index, one last time, twelve final limbs | Three zero cells | Three cells sharing that time | Journal demand plus the owned append/rollback protocol |

## Immutable input

A one/sixteen-cell input batch can consume one authoritative input fact per
row and use its data word directly in both history endpoints. It must not
take a separate unauthenticated initial value or unrelated final value.
The current input fact binds run, globally unique owner, 59-bit index and
the exact four data limbs, including deterministic boundary zero padding.
[Existing input contract](https://github.com/morgana-gpt/zoltraak/blob/a45997670684214b5a1ad7098d9300259a49445c/ZoltraakEVM/ZkEvm/Circuit/RootInputHistory.lean#L3-L21).

Before adding a second sorting protocol, determine whether the admitted
fact stream already guarantees unique owner/index pairs. If so, keep that
linear uniqueness guarantee and batch the rows directly. If the prover
chooses a sparse declared-key set, the batch cursor must additionally
prevent duplicate initial declarations. In both cases the facts must be
derived from the admitted message; merely naming an input word is not
authentication.

## Code

Code can share readonly endpoint construction, but its scanner is semantic
work. It derives the precomputed JUMPDEST bitmap with the carried PUSH-data
countdown, canonicalizes final-word padding, and handles the first-word
property. Snapshot loading additionally binds the real RAM source. Hashed
loading binds the exact original bytes to the code manifest through its
hash protocol. A generic scratch loop cannot replace these obligations.

Prefer inlining readonly history endpoints into the existing scanner, or
consuming a precise certified-code-row receipt if there is a separate
provider. A separate helper that simply duplicates all raw/bitmap words and
their cursor would add frames without reducing semantic work. Keep the
hash/preimage assumption separate from sorted-key and lifetime checks.

## Journal

Journal rows are triples: header in namespace 8, key in 9 and previous
value in 10, all at one trail index and one actual timestamp. Both the
declaration and every append/rollback writer must preserve that common
timestamp. Per-key final promises do not establish the writer invariant.
[Journal ABI](https://github.com/morgana-gpt/zoltraak/blob/786d1fda8d75b7c8564737f106519d5aebb587ca/ZoltraakEVM/ZkEvm/WordDsl/JournalProtocol.lean#L30-L43).

Use journal batches of one or sixteen **indices**, each emitting/consuming
three history cells. Share one key order check, key limit check and final
time check per index. Keep the existing journal cursor channel 23 and demand
24, with the journal head/frontier protocol controlling append and rollback.
Do not independently admit namespaces 8/9/10 through the ordinary scratch
anchor. The preceding declaration contract already grouped these triples;
the migration should preserve that design while reducing its size variants
to 16/1.
[Existing journal declaration](https://github.com/morgana-gpt/zoltraak/blob/a45997670684214b5a1ad7098d9300259a49445c/ZoltraakEVM/ZkEvm/Circuit/StorageJournal.lean#L24-L66).

For the straightforward direct layout, a journal batch of n indices has
four context inputs, fourteen row inputs per index, three checked
differences per index and one next cursor: 5 + 17n primary words. The
expected counts are 22 words for n = 1 and 277 for n = 16. These source
layout estimates were subsequently confirmed by compiling the direct
journal provider. They preserve the triple invariant
and share its scalar checks, rather than implementing three unrelated
scratch batches. They authenticate no initial account/storage root; that
belongs to the storage-proof protocol.
