# Direct EXTCODECOPY lowering proposal

This records the reviewed source design for EXTCODECOPY (0x3C). The
implemented seven-body checkpoint and conditional executable evidence are
described in [EXTCODECOPY in the word DSL](Word-DSL-external-code-copy.md).
The design uses the current word DSL, account histories and shared copy
engine. No chiplet, channel, resource-history format or hot-context field is
added.

## Operands and account access

The four operands, from the top of the stack, are the complete account
address word A, RAM destination D, code offset O and byte count L. Each is
an EVM word represented by four little-endian 64-bit limbs. The target is
a = A mod 2^160; the ignored upper 96 address bits are still authenticated
as part of the actual stack cell. Stack height H satisfies 4 ≤ H ≤ 1024.
The successful height is H−4.

The actual frame field 0x102 supplies the transaction scope s. Its persistent
epoch is not the account-history scope. The target warmth record is kind
14, owner a, transaction scope s, key zero, with canonical value w ∈ {0,1}.
The access price is A(w) = 2600 when cold and 100 when warm. A successful
access writes warmth 1. A cold successful access appends a real kind-14 undo
record at the owned journal head, including when L = 0. These access rules
follow [EIP-2929](https://eips.ethereum.org/EIPS/eip-2929#storage-read-changes).
The opcode is allowed in a static frame; it neither creates/touches the
account nor writes a lifecycle flag.

## Price and memory admission

For nonempty successful execution the opcode price is
P = A(w) + 3·ceil(L/32). There is no additional three-gas opcode base.
Subtract P immediately. Then pay C(N)−C(M) immediately for growth, where
C(x) = 3x + floor(x²/512), M is the old paid extent and
N = max(M, ceil((D+L)/32)). The source keeps all operands until admission;
it does not truncate a high limb into a valid small request.

The within-paid conformation proves its complete required extent is at
most M and makes no memory-pricing call. The growing conformation binds the
existing `memory_expand` receipt with arguments [G−P, M, D₀..D₃, L₀..L₃]
and results [remaining gas, new paid extent]. The
[existing memory helpers](https://github.com/morgana-gpt/zoltraak/blob/58f745971826d8210c36019a0458e0a402a411e4/ZoltraakEVM/ZkEvm/WordDsl/Memory.lean#L46-L97)
perform the actual complete geometry checks and charging.

Successful nonempty requests retain the existing admitted profile:
D,L < 2^26, the complete required extent fits 21 bits, and gas < 2^32.
These bounds constrain every high limb; extracting a low limb is not an
admission proof. The pooled rare body retains full D and L in its actual
`memory_quote` arguments, so oversized geometry cannot become successful
through a truncated quote. The original 256-bit code offset O is never
restricted to this RAM width.

When L = 0, pay A(w), consume four stack entries, preserve the paid extent
and transfer to the authenticated successor. Authenticate the address and
the literal zero length cell, context, warmth, and any real cold append.
Do not read D or O, impose bounds on them, call memory pricing, read target
metadata, or launch a copy job. The executing program's successor-code
fetch remains necessary and is distinct from reading the target's code.

## Original target code and zero padding

For a successful nonempty request, read the target's actual kind-16 key-2
metadata at block scope zero and advance its timestamp without changing its
value. It is [nonce, original code owner, packed size/existence, persistent
epoch]. Decode the complete packed size using the current
[metadata contract](https://github.com/morgana-gpt/zoltraak/blob/58f745971826d8210c36019a0458e0a402a411e4/ZoltraakEVM/ZkEvm/WordDsl/AccountProtocol.lean#L23-L86).
Neither balance nor code-hash histories are needed. Admission already binds
this owner and original size to the actual immutable code object; the
source does not invent a new hash or state-root predicate.

Let that size be S and code owner be R. If the full 256-bit O < S, set
V = min(L, S−O) and source address B = O. Otherwise set V = 0 and B = S.
Only V is a valid source prefix. The engine writes all L destination bytes,
zero filling the remaining L−V bytes. It advances the source by valid bytes
only. S = 0, O = S, a nonzero high offset limb and O = 2^256−1 all produce
a wholly zero-filled request, without a target-ROM history read.

The metadata is the current original target's code, not a transaction-start
snapshot and not the CALL resolver's redirected code. For an EIP-7702
account, copying the 23-byte delegation indicator must not copy the
delegate's execution bytes or warm the delegate. This distinction follows
[EIP-7702's code-reading rule](https://eips.ethereum.org/EIPS/eip-7702#delegation-indicator).

## Copy ownership and completion

At opcode timestamp t, emit the unchanged
[copy messages](https://github.com/morgana-gpt/zoltraak/blob/58f745971826d8210c36019a0458e0a402a411e4/ZoltraakEVM/ZkEvm/WordDsl/CopyProtocol.lean#L21-L42):

- Cursor 17: [17, run, t, t+1, 5, R, B, frame, D, L, V, 0].
- Saved control 7: [7, run, t, dispatch, frame, executing code, next PC,
  immediately charged packed hot, executing code size].

Source namespace 5 and destination namespace 0 are distinct even if their
numeric owners coincide. Copies are forward; no new alias or alignment
conformation is needed. The shared engine chooses its existing full-word,
fragment and zero-fill bodies. Its
[pending/completion join](https://github.com/morgana-gpt/zoltraak/blob/58f745971826d8210c36019a0458e0a402a411e4/ZoltraakEVM/ZkEvm/WordDsl/CopyResources.lean#L351-L384)
retains whole-ticket < subjob-ticket and actual completion time. Completion
6 joined with saved control 7 is the only nonempty-copy route back to
execution control. No guessed copy result or private completion receipt is
accepted. Target bytes outside the copied interval remain unchanged.

## Proposed source bodies and rare policy

Use six optimistic bodies: warm/cold × empty/within/grow. Use one pooled
pessimistic body for this opcode. There are seven additional source IDs;
the shared copy engine and memory helper catalogue are unchanged.
Warm/cold specialization keeps the common optimistic path free of masked
journal-field products. No per-invalid-byte body is introduced.

The pooled body covers gas/stack/geometry failures and a completed copy
whose fetched successor is undefined. All admission selectors are computed
Booleans; quoted gas/extent/failure are bound by a real `memory_quote`
receipt. Authenticate the address/context/warmth when base gas and stack
admit an access, the full length when access gas admits it, D only when a
nonempty memory quote uses it, and O/target metadata only for an actual
nonempty execution. Inactive resource tuples must be entirely zero, and
strict timestamps must be correctly gated. Cold journal activity is
performed × (1 XOR w), with the same fully zero warm/failure tuples used by
the accepted account-read rare bodies.

A genuine failure preserves PC, height, extent and resource values, clears
gas and enters shared fault. A completed undefined-successor copy retains
its real stack/memory/warmth/undo effects, advances PC, then clears gas and
enters shared fault only after the actual copy completes. As in the existing
copy-opcode rare path, a failed or empty rare job can use a zero-length
cursor plus saved fault control; it performs no data history read. Every
defined successor, including STOP/EOF and defined-but-unmigrated opcodes,
rejects the completed rare choice through the full fork OpcodeDefined table.

## Source ownership and proposed validation

The implementation would be isolated in `WordDsl/ExternalCodeCopy.lean`,
owned by the arithmetic/copy agent. Existing CopyOpcodes records, account
records, StackStep, account metadata ABI and copy cursor ABI stay exact.
No shared-helper change is required: existing StorageJournal head/triple
constructors support the target-owner undo header, and the rare masked
append can be authored as a private pure source fragment. It is not a
separate component or a read/write service. A context-only scope slice can
avoid materializing irrelevant owner/static projections while preserving
the complete authenticated 0x102 payload and its current meaning.

The bounded gate should visit all seven bodies and connect the actual
AccountDeclarations, JournalDeclarations, memory helpers, copy engine and
continuation. Cases include empty copies with arbitrary high D/O; warm and
cold within/growth; aligned and unaligned partial tails; absent/empty code;
O = S and a nonzero high O limb; a delegation indicator with different
delegate bytes; actual gas/geometry faults; and a completed copy followed
by an undefined byte. Mutations must cover code owner/size, warm scope,
undo header, quote result, valid-prefix count and copy completion. Admission
facts and code-object authenticity remain named boundaries unless an actual
existing producer closes them. This is not an MPT, transaction-admission,
CREATE or settlement completeness claim.
