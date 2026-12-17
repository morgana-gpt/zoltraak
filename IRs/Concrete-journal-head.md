# Journal head chronology and checkpoint binding

**Status:** This review identified the missing chronology/checkpoint premise
in the former three-word head protocol. The [four-word frontier repair](Concrete-journal-frontier.md)
is now implemented and closes seven complete message executions, including
unchanged-head checkpoints, repeated rollbacks and CREATE outcomes. The
[journal-clearing specialization](Concrete-journal-zero.md) is integrated with it.
The stated resource/refinement theorems remain proof obligations.

The references pin the published pre-repair source at
`4653c7e215e9581f0f0aae19d6face452db72dbd`.

## Finding: the resolved packet does not authenticate the checkpoint

`storageJournalHead` is exactly `[21, run, H]`:
[StorageJournal.lean:10–14](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/StorageJournal.lean#L10-L14).

The resolver's output packet consists of the prepared 32 scalar fields, followed
by selected code/native/delegation fields and target metadata. Resolver head
input 72 is a separate resource port; it is not included in that output packet:
[CallResolution.lean:111–133](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/CallResolution.lean#L111-L133).
The delegated resolver similarly has separate head input 62 and does not add it
to the resolved payload.

Entry's `resolvedCallRecord` binds only inputs 0–41:
[CallEntry.lean:14–20](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L14-L20).
The checkpoint is input 69, outside that payload. For plain entry,
`headAfter = top`, so the head receive/send are identical:
[CallEntry.lean:128–132](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L128-L132),
[CallEntry.lean:208–216](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L208-L216).

Algebraically that pair contributes zero to the multiset equation for every H.
It therefore cannot justify the premise “H is the current execution head.”
The child cold write saves this same input 69:
[CallEntry.lean:240–251](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L240-L251).
Fresh frame ownership and timed cold history bind its later persistence; they
do not independently establish its current-head provenance when first saved.
The failure return's H ≥ mark guard is a bound, not that missing provenance:
[FrameReturn.lean:74–89](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L74-L89).

Conclusion: no inspected resolved or cold field independently closes this gap.
Adding H to the resolved packet alone would repair its local provenance only
if the resolver itself acquired a chronology-correct head. It would not solve
the next finding.

## Finding: index order is not execution-clock order

Changing the head imposes head-value equations such as H' = H + k. Individual
journal histories also impose their own prior-timestamp < operation-clock
constraints. These are different constraints. Writes at different indices do
not share a memory-history timestamp edge. The head packet has no clock, and
there is no cross-visit inequality saying that its successor visit occurs later
on the execution timeline. For a representative append see
[PersistentStore.lean:97–126](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/PersistentStore.lean#L97-L126).

The rollback segment itself is better structured: its cursor contains the next
operation clock, each pop increments that clock and decrements H, and done binds
H = mark:
[Journal.lean:19–41](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/Journal.lean#L19-L41),
[Journal.lean:54–74](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/Journal.lean#L54-L74).
But entering and leaving that segment still uses an unversioned head:
[FrameReturn.lean:130–163](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L130-L163).
Thus the existing ports do not establish that the head transitions are the
journal-event subsequence of the single execution timeline. This concern
predates the clearing optimization and affects checkpoint/rollback semantics.

## Recommended minimal chronology-bearing protocol

Keep the dedicated head packet and add one 64-bit frontier word:

J(run, f, H) = [21, run, f, H].

Here f is a lower bound on the clock of the next journal-head event. It is not
a monotone head value and is not necessarily the last memory timestamp. Use
full 64-bit clock/index domains and reject overflow as in the existing clock
protocol. No new component, service, channel or hot-control field is needed.

For every component that observes H semantically or may append, at its already
authenticated operation clock c:

* Receive J(run, f, H), require f ≤ c.
* Emit J(run, c + 1, H'), with checked c + 1 and the existing append equations.
* Do this even when H' = H, including a plain child-entry checkpoint. The receive
  and send then differ in the frontier, and the checkpoint comes from a genuine
  matched receive.
* A true no-head path need not gain a head interaction. Ordinary arithmetic,
  pure helper jobs, successful child return without journal mutation, and
  empty-call completion without a saved checkpoint can leave J untouched.

A previous-frontier scalar is required at these clients. The selected repair
appends it to each receiving raw ABI, preserving its earlier argument prefix.
It remains a full 64-bit value. Previously ignored old-value hints remain
ignored. The four-word packet is still far below the global tuple limit.
There is one scalar comparison and no new resource access/visit. Costs have
not been measured in this read-only review.

Why f ≤ c rather than f < c: a rollback join or other boundary may resume
execution at its existing completion clock. The next journal event at that
clock must be allowed. An ordinary head event still strictly advances the
frontier because c + 1 > f.

### Admission and settlement

Admission emits J(run, 0, 0), replacing its current unversioned head.
The initial frontier is a lower bound on the first authenticated event clock:
[RootAdmission.lean:85–97](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/RootAdmission.lean#L85-L97).
Success settlement receives J(run, f, H) with f ≤ resultClock and retires it.
Failure settlement receives the same authenticated head and transfers it to
root rollback. There is still no public head endpoint. The existing success
and failure sinks are
[RootSettlement.lean:29–35](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/RootSettlement.lean#L29-L35),
[RootSettlement.lean:42–53](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/RootSettlement.lean#L42-L53).

### Rollback transfer

Retain the existing flag-9 cursor `[9, run, nextClock, H, mark, frame]`.
A nested return at clock c consumes J with f ≤ c and starts rollback at c + 1,
just as its current return stage does. Pops retain their checked clock + 1 and
H − 1. Done produces the existing completion at clock d; the authorized join
emits J(run, d, mark), not a reconstructed last-write timestamp. The resumed
parent may execute at d because the next event checks f ≤ c.

The root failure path currently starts its terminal rollback at resultClock
rather than resultClock + 1. It can retain this behavior: it retires head ownership
and never returns J. Treat its metadata transfer before the first pop as an
explicit fixed phase at that clock. This phase is not a resource write. Its
root-only completion must remain joined to its root failure pending packet,
with fresh frame/lifecycle ownership; it must not be usable as a nested head
restoration. Current separate pending87/root completion is shown at
[RootSettlement.lean:59–67](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/RootSettlement.lean#L59-L67).
Alternatively advancing root failure once gives a uniform transfer rule, but
that extra metadata tick is not needed for the proposed invariant.

An additional rollback-cursor frontier is unnecessary. The cursor's existing
nextClock already carries the temporal lower bound. Internal done/join stages
can share that clock with a fixed acyclic phase order; every returning
J→rollback→J segment strictly increases its frontier. Within rollback, pops
strictly increase clock and decrease H.

### Checkpoint meaning

CALL saves the bound incoming H after target/delegation warmth resolution and
before call-entry transfer/touch writes. Plain entry must authenticate that
observation even if it appends nothing. The saved cold mark needs no extra
epoch: fresh frame ownership and timed cold writes already bind its origin.

CREATE preserves its intended internal cut: its mark is incoming H plus the
optional target-warmth append, before constructor account/value effects:
[CreationEntry.lean:36–59](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/CreationEntry.lean#L36-L59),
[CreationEntry.lean:172–180](https://github.com/morgana-gpt/zoltraak/blob/4653c7e215e9581f0f0aae19d6face452db72dbd/ZoltraakEVM/ZkEvm/Circuit/CreationEntry.lean#L172-L180).
The new protocol authenticates the incoming head; it does not alter these cuts.

## Exact theorem obligation

Suggested statement name: `journal_head_refines_execution_order`. This is a
mathematical statement for future formalization, not a theorem added by this
review.

Let V be a finite accepted, fully closed multiset of component visits for one
admitted run. Assume:

1. The execution/control and continuation protocols refine a unique active
   execution timeline T, from genuine admission to settlement. Each journal
   event's operation clock and frame are bound to its position in T. Its ordinary
   journal-event clocks strictly increase along T; helper phases with the same
   clock have their explicitly acyclic order. This control-timeline theorem is
   an explicit dependency, not asserted proved here.
2. There is exactly one head source J(run, 0, 0), one terminal sink,
   no externally supplied J/9/8/pending packets, and every allowed head producer
   and consumer follows the rules above. Each ordinary event has exactly one
   incoming and one outgoing active head carrier. Rollback transfers preserve
   that single ownership through their cursor and authorized completion join.
3. Nested rollback has one authenticated checkpoint from a fresh child frame,
   bound pending/return packets, mark ≤ H, and the existing checked pop rules.
   Root terminal rollback has no route back to a nested J restoration.
4. Journal memory declarations initialize the complete declared capacity to zero;
   capacity includes every index used before a later pop. Every active append
   writes its compact contiguous indices and every pop restores its authenticated
   KV word. Journal cells and head clocks do not wrap.

Then:

A. All active journal carriers belong to one rooted trajectory. Its ordinary
   events and nested rollback segments occur in the same order as the journal
   events of T; no detached head/rollback cycle exists.
B. Every J receive binds exactly the logical journal head immediately before
   that event on T. Each saved CALL/CREATE mark is precisely its specified cut
   of that trajectory, rather than an independently chosen numeric bound.
C. While rollback owns the cursor there is no simultaneously available execution
   head; its successive pops remove the actual live suffix down to the saved
   mark. Restored J contains that mark and the actual completion frontier.
D. With cleared pop values, after every event, all declared indices j ≥ H have
   zero values in namespaces 8, 9 and 10, with their genuine common timestamps.
   Values below H remain the live undo prefix. This also holds while rollback
   owns the logical head.

Proof structure: permutation balance gives a matching of the one-in/one-out
carrier visits, hence a rooted path plus possible cycles. Every ordinary J→J
edge strictly increases f; every returning nested J→rollback→J segment does
likewise. Pop-only cycles are excluded by strict clock/head progress and the
acyclic done/join phases. Root rollback ends at the terminal sink. Thus there
are no extra cycles and exactly one trajectory. The f ≤ c and f' = c + 1 rules
order its events by their authenticated execution clocks, identifying it with
T's journal-event subsequence. Induction along that trajectory proves B–D.

## Corrected zero-tail simulation dependency

The simulation in `Concrete-journal-zero.md` is valid only under the ordered
head/timeline refinement above (or an equivalent explicit sequential assumption),
plus the journal-cell ownership/declaration assumptions. Equality of the old/new
live prefix alone does not establish that this prefix belongs to the current
execution point. The old three-word head ports do not discharge this dependency.

Once the dependency is established, both representations agree on actual head,
KV, control, clock and live entries below H. Append and pop read the same live
state; clearing differs only in the unused suffix. The simulation must include
checkpoint capture and ownership transfers, not only individual memory writes.
The completed executable traces in the earlier handoff demonstrate that their
chosen sequential schedules close; they are not a proof of universal chronology.

Recommendation: keep the journal slice pending, or explicitly conditional, until
the chronology-bearing protocol is integrated and its theorem contract is stated.
No timestamp sorting in the host witness coordinator is a substitute for the
necessary component constraints.

## Source/API scope for the implementation owner

Head helper definitions: StorageJournal, AccountOpcodes.
Ordinary observers/appends: StorageOpcodes, PersistentStore, AccountOpcodes,
SelfDestruct, LogOpcodes, CallResolution, CallEntry, CreationPrecheck,
CreationEntry, CreationReturn, RootCreationReturn.
Ownership endpoints/transfers: RootAdmission, RootCallEffects, RootCreationEntry,
RootSettlement, FrameReturn, CreationReturn, Journal.

Maintain the existing flag-9/8 cursor/completion shapes if using the rule above.
Update generic head consumers/reporters and maintained message plans that decode
flag21 or supply previous-frontier inputs; root/public claims need no new field.
All head packet producers, including no-change paths and root fresh append
paths, must be covered. A separate inspection of individual client layouts is
needed before promising that every raw input arity can remain unchanged.
