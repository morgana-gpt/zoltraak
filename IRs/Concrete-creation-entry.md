# Creator precheck and nonce admission

Current journal-head argument additions and costs are specified by the [frontier ABI](Concrete-journal-frontier.md). Earlier family cost tables below are retained measurement snapshots unless explicitly refreshed.

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

## Definition 1. Creator precheck

A **creator precheck** consumes the
[prepared creation](Concrete-creation.md#definition-6-prepared-creation)
produced by CREATE/CREATE2 preparation. It either forwards a failed source
to the shared fault dispatcher, resumes a completed source with a zero result
after a creation soft failure, or increments the creator nonce and emits an
[admitted creation](#definition-6-admitted-creation).

These are concrete resource-level components in
[CreationPrecheck.lean](../ZoltraakEVM/ZkEvm/Circuit/CreationPrecheck.lean).
The parent frame is paused during the protocol. Its initcode price and exact
memory growth have already been charged, and its zero result slot has already
been reserved by preparation. This stage performs no opcode fetch or stack
visit, allocates no child, and issues no address or code-loading request.

## Definition 2. Creator records and stage clock

The **creator** is the low 160 bits of the authenticated context in the
prepared creation. The following 64 bits select its transaction generation.
No address truncation or new account-state assumption is supplied by private
precheck inputs.

The **creator records** read by completed-source prechecks are:

| Resource | Key | Value |
| --- | --- | --- |
| Account KV namespace 16, creator and generation | 0 | Full 256-bit balance. |
| Account KV namespace 16, creator and generation | 2 | `[nonce64, codeHandle64, codeSize64, exists]`, with Boolean exists. |
| Parent cold namespace 4 | `0x104` | `[parentDepth, 0, 0, 0]`, with 0≤parentDepth≤1024. |

The **stage clock** is the clock in the prepared creation. Every newly read
record has a previous timestamp strictly below this clock, and its outgoing
history record uses this clock. The creator balance and parent depth never
change. The metadata value changes only on
[nonce admission](#definition-5-nonce-admission).

Both completed-source branches read all three records. The balance comparison
uses the complete 256-bit balance and creation value. It imposes no total
supply bound, reduced balance width, or relationship to a future target.
The metadata code handle, code size and exists bit are preserved exactly.

## Definition 3. Failed-source abort

A **failed-source abort** consumes a prepared creation with sourceFailed=1.
It emits execution control for shared fault dispatch 65536, using the saved
original PC, height and paid extent, with gas zero. Its clock is the prepared
creation's stage clock: this administrative forwarding performs no resource
visit and does not consume another clock.

This component reads no creator account, cold field, stack slot, journal head
or undo cell. It does not clear returndata or perform a creation effect. The
shared fault and enclosing frame-return protocol remain responsible for
exceptional frame retirement and any enclosing rollback.

## Definition 4. Creator soft failure

A **creator soft failure** consumes sourceFailed=0 and holds exactly when

`parentDepth≥1024 ∨ creatorBalance<creationValue ∨ creatorNonce=2⁶⁴−1`.

One pooled component handles every combination of these conditions. Invalid
depths above 1024 are rejected as malformed frame state. A maximal creator
nonce cannot increment, while nonce 2⁶⁴−2 is admissible and increments to the
maximal nonce.

The nonce and every other account value remain unchanged. The parent cold
returndata descriptor `0x101` and RETURNDATASIZE field `0x3d` are read and
overwritten with zero at the stage clock. Their previous timestamps must also
be strictly below that clock. These frame-local updates require no account
undo entry. The existing zero result slot remains untouched; exclusive parent
frame ownership prevents another component from changing it while paused.

The component resumes the saved cached dispatch at stageClock+1, with saved
resumePC, postHeight, code size and paid extent. An ordinary successor retains
all gasAfter. This is equivalent to forwarding gas and immediately refunding
all of it on a precheck failure; no EIP-150 split is needed here. If the cached
dispatch is 65536, the source completed with an undefined successor, so
resumption instead supplies gas zero to shared fault. Neither case reverses
the initcode or memory charges already paid by preparation.

Soft failure allocates nothing, changes no warmth or account lifecycle flag,
does not append a journal entry, and does not consume the journal-head token.
It performs none of the effects belonging after a future child checkpoint.

## Definition 5. Nonce admission

A **nonce admission** consumes sourceFailed=0 and requires all three creator
soft-failure conditions to be false. It increments the low nonce limb of
metadata key 2 by one, preserves the other three limbs, and appends exactly
one account-metadata undo entry.

Let t be the index in the owned journal-head token `[21, run, t]`. Admission
consumes that token, rejects t+1 overflow, and emits `[21, run, t+1]`. At journal
index t it overwrites the three existing, coupled history cells:

| Namespace | Appended value |
| --- | --- |
| 8 | Undo header containing 160-bit creator address, namespace kind 16 and 64-bit generation. |
| 9 | Key word `[2, 0, 0, 0]`. |
| 10 | The complete previous metadata word. |

The three prior cells are authenticated at one common timestamp strictly
below stageClock. All three outgoing cells use stageClock. The root's
[journal declarations](Concrete-resources.md) supply and close these coupled
histories; an append does not create a journal read/write service or a fresh
allocation. A later append may overwrite previously used cells after their
trail index has been released by rollback.

This nonce append occurs before address resolution, target warming, target
collision checks and the future child checkpoint. The future child checkpoint
must therefore save the head after this append. Rolling back that child stops
at the saved head and preserves the creator nonce increment. An ancestor
checkpoint preceding the append includes this entry in its rollback suffix,
so the existing `revert_word` restores the original metadata, including nonce.
The undo header uses ordinary account namespace 16; no new storage epoch or
storage-clearing rule is introduced.

Admission does not reset returndata yet or mutate the creator balance. There
is no target address at this stage and no assumption that it differs from the
creator. If a later derived target aliases the creator, its metadata lookup
must observe this already-incremented metadata at a later clock. The old nonce
is carried separately for ordinary CREATE address derivation.

## Definition 6. Admitted creation

An **admitted creation** is the following 29-word channel flag 45 record:

`[45, run, ticket, clock, opcode, parentFrame, parentCode, resumePC, gasAfter, postHeight, codeSize, paidWords, cachedDispatch, context0, context1, context2, context3, value0, value1, value2, value3, salt0, salt1, salt2, salt3, initOffset, initLength, oldCreatorNonce, parentDepth]`.

Fields 1 through 26 preserve the prepared creation, except that clock becomes
stageClock+1. Field 27 replaces sourceFailed with the original creator nonce;
field 28 appends the authenticated parent depth. In particular gasAfter stays
unchanged even when cachedDispatch=65536: creation effects and child execution
must still complete before the parent's undefined successor can fault.

The creator precheck owns its consumed channel flag 43 continuations and emitted
channel flag 45 continuations, including every possible emitted payload. Composition
must prevent a second implementation from forging an admission or nonce
append. The shared journal head is used through its linear protocol. The
global account histories, parent frame histories and undo histories must be
closed against their actual declared boundaries.

## Component inputs and measured cost

The factory `creationPrecheckWorkers` provides three IDs. All input words are
64-bit carriers, with full values represented by four low-first limbs.

| Physical words | Common meaning |
| --- | --- |
| 0–26 | The prepared-creation payload, excluding channel flag 43; the failure field is matched as a literal by each component. |
| 27 | Parent depth. |
| 28 | Prior depth timestamp. |
| 29–32 | Creator balance. |
| 33 | Prior balance timestamp. |
| 34–37 | Creator metadata. |
| 38 | Prior metadata timestamp. |

The abort component has only the 27 payload carriers and no extra resource
inputs. Admission has 54 carriers: word 39 is the trail head, words 40–51 are
three reserved old undo-value slots (ignored), word 52 is their common actual timestamp, and appended word 53 is the previous journal frontier. Soft failure
has 49 carriers: words 39–42 are the old return descriptor, word 43 its
timestamp, words 44–47 the old return size, and word 48 its timestamp.

| Component | Boolean rows | Active resource visits |
| --- | ---: | ---: |
| `creation_source_abort` | 0 | 0 |
| `creation_creator_soft_failure` | 902 | 5: balance, metadata, depth and two return fields. |
| `creation_creator_admit` | 837 | 6: balance, metadata, depth and three undo cells. |

The largest tuple has 29 words. Account values and journal writes use inline
ports. There is no account-read, nonce-write, stack-write or journal-append
service component, and there is no big-integer multiplication.

## Composition boundary and refinement statement

The [implemented address/code stage](Concrete-creation-code.md) derives the address using oldCreatorNonce for CREATE or
the salt and authenticated initcode digest for CREATE2, warm the target before
the child checkpoint, apply collision rules and account initialization, handle
target/creator aliasing, and perform journaled value transfer. They must place
the child checkpoint after the creator nonce append and target warming, split
gas, execute initcode, enforce runtime code and deposit rules, authenticate or
install code as appropriate, and complete the parent result/returndata. These
operations are implemented by the separate [launch](Concrete-creation-launch.md)
and [deployment/return](Concrete-creation-return.md) families. Amsterdam
account-creation state gas is disabled in the current profile.

Account/trie authentication and root input/output binding remain caller
obligations. A code-loader digest is not an account authentication proof by
itself: existing code must be bound to the authenticated account code hash,
and a CREATE2 initcode digest must be bound to the intended source slice.
Ordinary CREATE does not need to hash initcode merely to execute it. No target
storage clearing, distinct-target assumption, or cryptographic shortcut is
part of this precheck.

The refinement statement to prove is: with valid prepared creations, exclusive
paused-parent and control ownership, and closed account/cold/undo histories,
the accepted complete traces are exactly failed-source abort, creator soft
failure, or creator nonce admission as defined above. Admission contributes
one ordinary metadata undo before the child mark; soft failure preserves all
account values and resumes the reserved zero. This and the composition with
address resolution, child execution and rollback remain unproved Lean
refinement obligations.

Twelve actual preparation-to-precheck executions closed their resource and
continuation boundaries: CREATE/CREATE2 admission, nonce 2⁶⁴−2, zero value and
balance, maximal nonce, depth 1024, full-width insufficient balance, combined
soft failures, source abort, empty initcode and undefined successors on both
admission and soft failure. Newly read timestamp, depth, metadata encoding,
head-overflow and wrong-branch failures were rejected by the actual matrices.
An actual `revert_done` at the post-append child mark preserved the increment;
`revert_word` from an earlier ancestor mark restored all four previous metadata
limbs. Coupled journal declaration and final-history boundaries also closed.
These rollback cursors are explicit frame-manager boundaries in this focused
execution; a complete child-launch/return integration is not claimed.
