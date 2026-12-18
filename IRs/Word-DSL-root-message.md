# Root-message completion and suspended journal ownership

## Level and scope

These three direct word-DSL bodies connect an actual terminal frame halt
to the existing journal rollback protocol. Arithmetic is expressed through
the word chiplets; resource operations remain inline owned messages. This
is message completion before irreversible transaction accounting and
account cleanup. It does not implement transaction admission, CREATE
deployment, fee settlement, the next-transaction gate or state-root
authentication.

The production catalogue is
[`RootMessage.components`](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/RootMessage.lean#L123).
The focused exporter is `ExportWordRootMessage.lean`. There is no private
settlement callee or new independent resource read/write component.

## Definition 1. Transaction-root identity

A **transaction-root identity** consists of
`[run, transaction_scope, root_frame, T, F_tx, F_block]`.
Run is the combined execution's journal owner. Transaction scope is a
fresh label below 2^31. Root frame is the actual frame authorized to
complete this message. T is the transaction-start clock; F_tx bounds
this transaction's completion, accounting and cleanup; F_block bounds
the combined execution.

These fields are represented by
[`TransactionRoot`](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/RootProtocol.lean#L14-L27).
This type itself adds no constraint. Lease consumption checks scope < 2^31,
T > 0, T ≤ halt clock, completion clock ≤ F_tx and F_tx ≤ F_block.
No address, account epoch, hot context or code metadata is copied into it.

## Definition 2. Terminal-root lease

A **terminal-root lease** is the eight-word owned packet

`[114, run, transaction_scope, root_frame, T, F_tx, F_block, rollback_mark]`.

Its future issuer must own actual ordinary root launch after irreversible
preparation and before reversible root-message effects. It captures the
actual incoming journal top as `rollback_mark`. It cannot choose a private
mark, infer root identity from depth or issue the lease twice.
That issuer is not implemented by this family.

A raw constructor halt cannot consume a terminal-root lease. A future
CREATE path must keep the captured mark in its constructor continuation,
validate deployment through the real finalizer, and only then release a
terminal halt and lease. No current CREATE issuer/finalizer is claimed.
This restriction is part of the
[published lease interface](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/RootProtocol.lean#L29-L41).

## Definition 3. Terminal halt

A **terminal halt** is the existing exact tuple

`[16, run, root_frame, halt_clock, status, gas, return_owner, return_offset, return_length]`.

Status 0 succeeds, 1 reverts and 2 fails exceptionally. The returned slice
is immutable RAM: it has no extra namespace selector. The
[existing halt constructor](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/FrameProtocol.lean#L3-L14)
defines this payload. Its actual producer supplies gas and returned-view
semantics, including zero gas/view on exceptional failure. This family
preserves those owned fields rather than inventing them.

The terminal-root lease binds the complete transaction-root identity; the
terminal halt matches its run and actual root frame. Child completion instead owns child token
25; this family neither consumes nor produces that token.

## Definition 4. Suspended root-message outcome

A **root-message outcome** is the fifteen-word owned packet

`[116, run, transaction_scope, root_frame, T, F_tx, F_block, completion_clock, status, gas, return_owner, return_offset, return_length, raw_refund, retained_top]`.

`raw_refund` is the actual signed 64-bit root-frame message refund delta
on success and zero on failure. It is not the full transaction's capped
refund or its prelude refund baseline. All return-view words retain their
full carriers.

The actual journal head is suspended in this outcome: `retained_top`
owns its continuation, and none of the three bodies emits a live
head-21 packet. The future irreversible accounting/cleanup chain must
consume this outcome before it can return the retained/rolled-back head
and open the next transaction's first stateful preparation.
The [published outcome type](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/RootProtocol.lean#L66-L83)
makes this incomplete settlement boundary explicit.

## Definition 5. Successful message completion

`root_message_success` consumes one terminal-root lease, a status-zero
terminal halt and the actual head `[21, run, frontier, top]`. It checks
frontier ≤ halt clock and rollback mark ≤ top. The committed prefix cannot
be dropped by supplying a smaller retained top.

The body reads the real cold-frame field at namespace 4, root frame,
key 0x103 as `[raw_refund, 0, 0, 0]`. Its previous timestamp is strictly
before the halt clock. The body preserves that exact value at the halt
clock and emits a root-message outcome one clock later, retaining the
actual top. The clock increment cannot wrap.
See the [success body](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/RootMessage.lean#L71-L91).

## Definition 6. Failure start and pending outcome

`root_message_failure_begin` consumes the lease, actual terminal halt
and actual head. A single field-product constraint
`(status XOR 1) · (status XOR 2) = 0` admits exactly status 1 or 2 in F64.
It checks the same leased mark/frontier and transaction clock bounds.

The body emits the existing rollback cursor
`[9, run, halt_clock, top, rollback_mark, root_frame]`. It also emits one
private thirteen-word pending packet

`[115, run, transaction_scope, root_frame, T, F_tx, F_block, status, gas, return_owner, return_offset, return_length, rollback_mark]`.

Both outputs come from the same owned lease/halt. Starting failure reads
no timed history, so rollback can start at the already fresh halt clock.
There is no extra tick or separate physical body for each failure status.
See [failure start](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/RootMessage.lean#L93-L104).

The existing actual rollback loop restores entries in reverse order and
clears the header/key/previous-value triple at each actual rollback clock.
The loop stops at the exact leased mark; a nonzero committed prefix stays
untouched. The [journal cursor/head constructors](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/JournalProtocol.lean#L30-L43)
are unchanged.

## Definition 7. Actual rollback join

`root_message_after_rollback` consumes both the pending packet and
`[8, run, root_frame, rollback_clock, rollback_mark]` from the actual
rollback loop. It matches the complete pending identity, status, gas,
return view and mark. It checks T ≤ rollback clock ≤ F_tx.

The body emits a root-message outcome at that actual clock, with the
same failure status/gas/view, refund zero and retained top equal to the
leased mark. It emits no live head. No private pending packet alone can
finish a failure.
See the [rollback join](https://github.com/morgana-gpt/zoltraak/blob/b24ae9997ffd87226417253ed0c442f132b6e37a/ZoltraakEVM/ZkEvm/WordDsl/RootMessage.lean#L106-L121).

## Ownership inventory

| Channel or history | Allowed producer | Allowed consumer / boundary |
| --- | --- | --- |
| 114: terminal-root lease | Actual root issuer, currently missing | Exactly one success or failure-start visit; a conditional owned input at this checkpoint |
| 115: pending failure | Failure start | Actual rollback join only; never an external endpoint |
| 116: suspended outcome | Success or actual rollback join | Future irreversible accounting; an explicit phase output at this checkpoint |
| 16: terminal halt | Actual terminal frame producer | Lease-matching root body |
| 21: live head | Existing execution/child protocol or admitted incoming phase head | Consumed and suspended here; no replacement head is minted |
| 9/8: rollback cursor/completion | Failure start / actual rollback loop | Actual loop / pending join; never an external shortcut |
| Namespace 4, key 0x103 | Existing root refund history | Success performs an exact read/preserve update |

The fixed channel audit found 114/115/116 unused in the then-current
Lean/Rust sources, documentation and component fixtures, including their
hexadecimal forms. No allocator channel, account lifecycle history,
account metadata or hot-context layout is changed. One channel-108
initializer/closure remains a combined-block obligation, beyond this
suspended phase.

## Compiled sizes

| Source | Primary words | Arithmetic images | Linked images | Receives / sends |
| --- | ---: | ---: | ---: | ---: |
| Success | 24 | 43 | 55 | 4 / 2 |
| Failure start | 21 | 36 | 46 | 3 / 2 |
| Actual rollback join | 15 | 10 | 16 | 2 / 1 |

Linked images include two compressed permutation words per tuple. These
are measured static layouts, not proving-time estimates. The generic undo
loop has its own visits and costs.

## Conditional executable validation

Five complete WHIR proofs accept actual terminal sources and these bodies:

| Terminal case | Leased mark / incoming top | Actual undo visits | Proof bytes |
| --- | ---: | ---: | ---: |
| STOP, signed refund −8 | 2 / 5 | 0 | 65,952 |
| Nonempty RETURN | 3 / 3 | 0 | 67,040 |
| Nonempty REVERT, repeated-key restoration | 2 / 4 | 2 | 68,984 |
| Empty REVERT | 5 / 5 | 0 | 67,672 |
| Exceptional fault | 5 / 5 | 0 | 65,904 |

The nonempty view is transported exactly. The two-entry failure restores
the actual current value 11 → 9 → 7 and clears only the suffix above
mark 2. Success retains its actual top rather than resetting to zero.

Eleven freshly generated false proofs reject missing/changed lease
authority, wrong root identity, duplicate root consumption, forged refund,
wrong mark/clock/status, omitted actual completion, an altered incoming
frontier and attempted rollback-to-zero substitution. Fourteen native
scope, clock, frontier, mark, status and refund-timestamp guards reject.

The fixture is conditional on one owned lease, the actual incoming head
and explicit prior control/refund/KV/journal snapshots. Valid prior journal
producers must respect their own writer disciplines, including never
journaling the sticky lifecycle key. Rollback 9/8,
pending 115 and terminal halts 16 are internal to the fragment. Its output
is the suspended outcome, so it does not add a private head adapter merely
to close channel 108. Actual append producers, root admission, prepayment,
irreversible accounting, cleanup/next-transaction control, CREATE,
signatures, state roots and block-wide journal closure remain separate.
No formal Lean equivalence theorem is claimed.

## Missing producers before transaction completion

The real lease issuer must bind the admitted root launch to the actual
incoming mark after irreversible preparation. It must also respect the
constructor-finalization restriction in Definition 2.

An actual irreversible accounting chain must consume the root-message
outcome and own its sender reimbursement/proposer-credit history writes.
Its authority must come from the same transaction's admitted/prepaid gas
budget, effective prices, sender/proposer identities and any prelude
refund baseline; remaining message gas alone cannot recover those values.
No caller-supplied accounting-complete bit or private callee is provided.

Only after that chain may the reviewed
[transaction-settlement plan](Word-DSL-transaction-settlement-plan.md)
seed lifecycle cleanup and return the live head. The next transaction's
gate must precede original snapshots and all account-dependent preparation.
Lifecycle job emission remains unchanged until that real control chain
is implemented.

The current terminal view is RAM only. Legacy root-native identity could
return a namespace-2 input view using an additional namespace word. That
optimization is not part of this ABI: a future native path needs a reviewed
terminal-view interface or an actual RAM copy. No native producer is
established by the current terminal-frame evidence.
