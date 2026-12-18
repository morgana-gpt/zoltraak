# Transaction settlement: proposed ownership protocol

## Status and level

This is a design for direct word-DSL components and their owned permutation
messages. The small conditional fresh-zero provider described in
[Definition 9](#definition-9-canonical-deletion-and-fresh-zero-authority) is
implemented separately; the settlement control chain is not implemented.
This document is not a Lean refinement proof, an RLP
encoding or a state-root authentication predicate. New messages below have
symbolic names; no new channel numbers are assigned by this document.

The implemented [account profiles](Word-DSL-account-declarations.md) initialize
and close raw histories. They do not yet execute account cleanup. This design
specifies how actual root completion can authorize cleanup, how cleanup covers
every required account, and how the next transaction waits for that cleanup.

## Definition 1. Existing root-message halt

A **root-message halt** is an existing frame halt whose frame is bound by the
[root lease](#definition-3-root-lease) to the admitted transaction root. Its
exact word tuple is

`[16, run, root_frame, clock, status, gas, return_owner, return_offset, return_length]`.

Status 0 succeeds, status 1 reverts and status 2 fails exceptionally. The
returned view is immutable RAM; this tuple has no output-namespace word.
The [published halt constructor](https://github.com/morgana-gpt/zoltraak/blob/e682ced5ad3a87643cef28f780df0c6463e5558e/ZoltraakEVM/ZkEvm/WordDsl/FrameProtocol.lean#L3-L14)
defines this interface. Root identity must come from the root lease, not a
guessed depth or an unbound frame input. The existing child-return path is
separate: it consumes the [owned child-frame token 25](https://github.com/morgana-gpt/zoltraak/blob/e682ced5ad3a87643cef28f780df0c6463e5558e/ZoltraakEVM/ZkEvm/WordDsl/FrameReturn.lean#L178-L185).

There is currently no direct word-DSL root admission or transaction-accounting
producer implementing the interfaces proposed below. The separately implemented
[root-message completion family](Word-DSL-root-message.md) provides only the
conditional success/failure/actual-rollback join, with a suspended head.
The older circuit [root-settlement family](https://github.com/morgana-gpt/zoltraak/blob/6cc7af39ef14f63f67b8695a9e64f94331d218ae/ZoltraakEVM/ZkEvm/Circuit/RootSettlement.lean#L26-L80)
is a reference for refund transport and rollback. Its literal-zero root mark,
per-message head retirement and extra output-namespace word cannot be copied
into the combined-block word protocol.

## Definition 2. Transaction preparation gate

A **transaction preparation gate** authorizes the first stateful preparation
of one transaction. For every transaction after the first, this gate consumes
both the preceding [settlement completion](#definition-10-settlement-completion)
and its exact retained [journal head](#definition-4-block-journal). Its
transaction-start clock T is strictly greater than the preceding cleanup-end
clock. The first transaction instead receives the block's admitted initial
gate and initial head.

The gate precedes original-value snapshots, sender nonce/balance reads and
other account-dependent preparation. Parsing and signature computation can
proceed independently, but cannot authorize a stale account read. Fresh
transaction-scope labels satisfy s < 2^31 and do not repeat in the combined
execution. A transaction scope is not an account epoch, a transaction hash or
the combined execution run.

The next [root lease](#definition-3-root-lease) is a later authorization. Keeping
these two authorizations separate prevents a correctly gated root entry from
using an original-value snapshot taken before the previous account deletion.

## Definition 3. Root lease

A **root lease** is one owned message

`RootLease(run, s, root_frame, T, F_tx, F_block, transaction_mark)`.

The root-admission producer emits it after irreversible transaction
preparation, immediately before reversible root-message effects such as value
transfer or contract creation. That producer captures `transaction_mark` from
the actual incoming journal head. It cannot choose the mark independently.
The root frame is fresh and has exactly one lease. T is the admitted
transaction-start clock; F_tx bounds all execution, rollback, accounting and
cleanup clocks for this transaction; F_block bounds the combined execution.
The producer establishes T ≤ F_tx ≤ F_block without clock wrap.

The missing root-admission producer must own the root launch and the lease
together. An explicitly owned enclosing boundary may temporarily supply this
interface, but that checkpoint does not establish full transaction admission.
A private callee or an externally supplied delete decision cannot replace it.

## Definition 4. Block journal

The **block journal** is the existing triple history and its one owned head
`[21, run, frontier, top]`. Here `frontier` is the head's observation timestamp
and `top` is the next undo index. The
[published constructors](https://github.com/morgana-gpt/zoltraak/blob/6cc7af39ef14f63f67b8695a9e64f94331d218ae/ZoltraakEVM/ZkEvm/WordDsl/JournalProtocol.lean#L26-L43)
already define the triple, rollback cursor, completion and head interfaces.
No new journal ABI or hot-context field is required.

The combined block has one channel-108 initializer/closure. Its
[head anchor](https://github.com/morgana-gpt/zoltraak/blob/6cc7af39ef14f63f67b8695a9e64f94331d218ae/ZoltraakEVM/ZkEvm/WordDsl/JournalDeclarations.lean#L20-L46)
authorizes one initial head and the matching row declaration demand. A
transaction does not initialize another empty journal.

Successful root messages retain their actual journal top. Failed root
messages roll back only to their leased `transaction_mark`, using the
existing cursor `[9, run, clock, top, transaction_mark, root_frame]` and
completion `[8, run, root_frame, clock, transaction_mark]`. A committed prefix
remains live. Rollback clears the failed suffix at actual timestamps, so later
appends may reuse cleared indices without resetting their histories. Frontier
is not a separate allocation high-water index.

## Definition 5. Post-message outcome and accounting

A **post-message outcome** preserves the root-message halt's status, unused
gas and returned view. On success, the root-halt join consumes the root lease,
halt and actual head, checks `frontier ≤ halt_clock`, and reads/preserves the
actual root cold-frame refund field 0x103. It saves the actual top and raw
signed refund word. On failure, it requires status 1 or 2 and `top ≥ mark`,
starts actual rollback to the leased mark, then joins its saved halt with the
matching completion. The saved refund is zero and the retained top is the
leased mark. No join can finish from a private saved halt alone.

The head is held as owned data in the saved post-message outcome while
settlement is in progress. No live head packet is available to launch another
transaction during that interval.

**Transaction accounting** is the irreversible fee/refund-cap phase that
uses this actual post-message outcome. Unused-gas reimbursement and proposer
credit can change account balances and therefore the empty-account predicate.
They must finish before the [cleanup cursor](#definition-7-cleanup-cursor) is
seeded. Their actual account/lifecycle writes belong to the same closed
histories. No current word source produces this accounting completion; raw
refund transport alone does not establish it. A first message-only checkpoint
must retain this explicit boundary rather than claim full transaction
settlement.

## Definition 6. Cleanup job

A **cleanup job** is one internal message

`CleanupJob(run, s, T, F_tx, owner_low, owner_middle, owner_high)`.

Each owned lifecycle-profile row emits exactly one cleanup job. Its fields
come from the same admitted lifecycle authority that initializes the four
kind-22 flags. The current
[lifecycle source](https://github.com/morgana-gpt/zoltraak/blob/6cc7af39ef14f63f67b8695a9e64f94331d218ae/ZoltraakEVM/ZkEvm/WordDsl/AccountDeclarations.lean#L161-L186)
does not yet emit this job; that is a proposed extension, with no final flag or
delete bit added to its admission fact.

Admission issues at most one lifecycle authority per owner and transaction
scope. All lifecycle histories are internal and close through these profiles;
valid clients cannot mint an uninitialized nonzero flag. There are no external
cleanup-job endpoints and no foreign cleanup-job producers. Thus every owner
that can require deletion supplies one job, while an untouched existing empty
account need not be enrolled merely because it is empty.

## Definition 7. Cleanup cursor

A **cleanup cursor** is one internal message

`CleanupCursor(run, s, T, F_tx, F_block, clock)`.

The actual post-message and accounting join seeds exactly one cleanup cursor
at a clock no earlier than the actual accounting completion clock.
Each account-cleanup component consumes one matching cleanup job and cursor,
reads actual histories whose timestamps precede `clock`, and emits the cursor
at `clock + 1`. The increment cannot wrap and remains at most F_tx. Account
history writes or preserved reads use the cleanup clock, without charging EVM
gas or appending reversible journal entries. A final join consumes the cursor
and the uniquely saved post-message outcome.

This gives the coverage argument without a trusted deletion list or count.
Every job must be consumed by conservation of owned messages. Cursor steps
have one input and one output, with strictly increasing clocks; hence no
private cycle exists. With one seed and one final join, every step lies on the
same path before that join. One job per owner prevents duplicate cleanup.
This argument requires the stated closed component ownership and canonical
authority admission; arbitrary public job/cursor endpoints would invalidate
it.

## Definition 8. Deletion predicate

Account cleanup reads actual postrollback lifecycle and account histories.
Let `created`, `destroyed`, `empty_touch` and `sticky_touch` be the canonical
kind-22 flags for this owner and transaction scope. Let balance, nonce, code
size and existence be its actual kind-16, scope-zero values. Define

`empty = (balance = 0) ∧ (nonce = 0) ∧ (code_size = 0)`

`delete = exists ∧ (destroyed ∨ ((empty_touch ∨ sticky_touch) ∧ empty))`.

The balance test is exact across all four limbs; an XOR fingerprint is not a
zero test. Require `destroyed ⇒ created`. This is the repository's selected
[final-presence predicate and lifecycle guard](https://github.com/morgana-gpt/zoltraak/blob/6cc7af39ef14f63f67b8695a9e64f94331d218ae/ZoltraakEVM/ZkEvm/Circuit/TrieAccountValue.lean#L62-L93),
specialized to a profile that owns complete metadata. Cleanup does not delete
an untouched existing empty account, and an already absent account does not
receive a new epoch merely for being absent.

Cleanup runs after rollback even when the root fails. Sticky RIPEMD touch is
not journaled, so failure does not imply an unchanged world map. Valid
lifecycle clients, including the prohibition on journal restoration of key 3,
remain necessary; endpoint equality alone does not prove those writer rules.

An initial implementation can have one keep body and one delete body. A third
common keep body can avoid account-field reads when destroyed, empty-touch
and sticky-touch are all zero. This is an implementation tradeoff for review,
not a measured component count or a separate service call.

## Definition 9. Canonical deletion and fresh-zero authority

When `delete` holds, cleanup reads the old balance, code-hash and metadata
histories, then writes at its cleanup clock:

| Fixed account key | New payload |
| --- | --- |
| 0: balance | four zero limbs |
| 1: code hash | four zero limbs |
| 2: packed metadata | `[0, 0, 0, fresh_persistent_epoch]` |

This is the internal absent-account representation. An existing empty-code
account retains the distinct Keccak(empty) hash convention. Code owner and
persistent epoch are VM bindings, not additional RLP fields.

The fresh epoch comes from the actual global nonrollback allocator:
`[27, next_owner]` is consumed and `[27, next_owner + 1]` is emitted, with no
overflow. The epoch is `next_owner`. The
[published allocator packet](https://github.com/morgana-gpt/zoltraak/blob/e682ced5ad3a87643cef28f780df0c6463e5558e/ZoltraakEVM/ZkEvm/WordDsl/CodeLoadingProtocol.lean#L15-L18)
is already runless. One global stream, or explicitly admitted disjoint fresh
ranges, spans the combined execution. Changing run labels cannot reset it;
`restored_epoch + 1` is not a freshness rule. Epochs allocated and later
discarded by rollback remain consumed.

Deletion also emits an owned authorization to initialize the new owner/epoch's
persistent history to literal zero at the cleanup clock, with lifetime through
F_block. No caller-chosen initial values or independent nonzero per-key fact
are permitted. Every requested key has one sorted declaration, and untouched
keys have the uniform zero interpretation. This authorization is necessary
even if no storage key of the new epoch is accessed in the current transaction.
The next original-value snapshot reads this settled active epoch.

The earlier persistent provider
[consumes admitted initial/final per-key facts](https://github.com/morgana-gpt/zoltraak/blob/6cc7af39ef14f63f67b8695a9e64f94331d218ae/ZoltraakEVM/ZkEvm/WordDsl/KvDeclarations.lean#L120-L151).
The separately implemented [fresh-zero extension](Word-DSL-kv-declarations.md#conditional-fresh-zero-persistent-initialization)
reuses the last word of kind-11 demand 111 and cursor 112 as an explicit
persistent-initialization mode. Mode 0 retains the fact-backed provider;
mode 1 consumes authority issued only by an owned fresh-epoch producer.
Its anchor and one/sixteen-row batches use literal-zero initial values and
actual private final histories. The original-value family continues to use
its separately typed transaction-start epoch in that packet position.

The settlement/reset producer still needs review and implementation. Mode-1 demands cannot
be arbitrary external boundaries or be minted by another provider. CREATE
must eventually issue the same authorization from its actual fresh allocation;
no current CREATE producer is claimed here.

## Definition 10. Settlement completion

A **settlement completion** is one owned message carrying

`SettlementDone(run, s, root_frame, end_clock, retained_top, status, gas, return_owner, return_offset, return_length, raw_refund)`.

It is emitted only by the final cleanup join, together with the exact journal
head `[21, run, end_clock, retained_top]`. The outcome fields retain the actual
root halt and refund/accounting provenance. No output bytes or fee equation
become authenticated merely because they are transported in this message.

The next transaction preparation gate consumes this completion and matching
head before any account-dependent work. Its later root lease captures that
head's actual top. At the end of the block, the block closer consumes the last
completion and the one channel-108 journal closure consumes the last head;
the same head is never consumed twice.

## Proposed transport sizes

All counts below include one symbolic tag word. They are tuple widths,
not primary-layout or proving-time estimates.

| Message | Words | Producer authority |
| --- | ---: | --- |
| RootLease | 8 | Actual root launch and incoming head |
| CleanupJob | 8 | One unique lifecycle-profile authority |
| CleanupCursor | 7 | Actual root/accounting completion, then prior cursor |
| SettlementDone | 12 | Final cleanup cursor and saved actual outcome |

Account cleanup operates inline on owned histories. It introduces no
independent account read/write component, full-width delete hint, duplicate
packed metadata vector or additional hot-context field. Compiled layouts and
the two-versus-three cleanup-body choice remain to be measured after review.

## Authentication and implementation boundary

Raw account profiles still close all histories, including retired or orphan
epochs. Those epochs are not equated to the final active-world storage trie.
The account's settled active epoch selects the storage root for its final
present-account leaf; ghost epoch and code-owner labels are not serialized
as RLP fields. Actual code bytes/manifest binding, account and storage trie
authentication, signatures, fee arithmetic and public output-byte binding
remain explicit enclosing obligations.

Before implementation, review the symbolic root/preparation/accounting
interfaces, cleanup-job ownership, and the proposed fresh-zero provider mode.
The first implementation evidence must include a failed root with a nonzero
leased mark, sticky cleanup after failure, a duplicate/omitted job attempt,
the next transaction's actual original-value snapshot, and preservation of
the one block-wide head/allocator streams. Such evidence is not yet claimed.
