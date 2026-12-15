# Contexts and resource lowerings in the proved base hierarchy

For the extended process with call slices, selectable conformations and rollback visits, see the [current guide](../IRs/README.md).

A caller suspends with a live stack and a partly written memory. A child uses the same local stack name and writes a shared key. On return the caller must find its stack and memory unchanged. Whether it sees the new value of the key depends on how the child exited.

This separates three questions. **Who owns the resource?** Context management resolves the name. **Which operations are legal?** Each resource checks its own history. **Where did a reply come from?** One tagged permutation can check cell continuity across the histories.

## The interfaces

The IRs describe programs with arbitrary local transitions. Each step supplies control before and after, and an ordered list of completed requests including replies. A claim binds the initial and observable final state. For each lowering we require equivalence of accepted claims after hiding the generated private operations. The resource law is stronger. For each fixed projected history, including every read reply, the upper service accepts exactly when a lower witness exists. A different implementation may change private operations.

| Layer | Exposed to a program | Eliminated on the way down |
|---|---|---|
| IR4 | Local names, shared stores, enter, commit, rollback and root exit | Implicit lifetimes and suspended control |
| IR3 | Explicit resource IDs, RAMlets, Stacklets, KV and revert-KV | Checkpoints and undo |
| IR2 | RAMlets, Stacklets and KV | Stack operations |
| IR1 | Default-initialized RAMlets and boundary-bound KV | Ordinary cell histories |
| IR0 | Local relations and tagged message balance | Target interface to permutation constraints |

[Program.correct](ZkEvm/IR/Program.lean) states the overall result for any claim q.

    source p.policy q ↔ p.target q

The left side runs legal transitions in order. The right side checks an unordered collection of fixed-port component visits and **one multiset equality** for control, requests and all resources. Each execution has finitely many requests. The program supplies a bound on the number per transition, and the compiler uses that count as its conformation index.

[Code](ZkEvm/IR/Levels.lean) is a typed language of resource checks. Its level index rules out Stacklets in IR1 and revert-KV below IR3. A product separates two token types. A choice binds shared private advice subject to a local constraint. The lowerings build relations on witnesses. They do not implement a prover. Each equivalence quantifies over arbitrary proposed replies.

| Pass | Lean entry point | Equivalence |
|---|---|---|
| IR4 → IR3 | [generate](ZkEvm/IR/Resolve.lean) and [lower43](ZkEvm/IR/Context.lean) | `generate_iff` and `lower43_iff` |
| IR3 → IR2 | [lower32](ZkEvm/IR/Levels.lean) | `lower32_iff` |
| IR2 → IR1 | [lower21](ZkEvm/IR/Levels.lean) | `lower21_iff` |
| IR1 → IR0 | [lower10](ZkEvm/IR/Levels.lean) | `lower10_iff` |
| Complete resource trace | [hierarchy](ZkEvm/IR/Context.lean) | IR4 acceptance iff a compiled channel balances |

## IR4 → IR3. Resolve ownership once

The application chooses the hot state H, continuation D, cold cell C, key K and value V. The hot state crosses every component boundary. A cold request reads or writes a numbered field of the active frame, initially set to the boundary default. A local transition can initialize fields on entry. The control ticket carries no array of cold fields or Stacklet heights. A field used on nearly every step may be cheaper in H. Compare its contribution to every ticket against the cost of its projected cell history.

The legal transition relation binds the hot state saved on enter and determines how a resumed value affects the next hot state. Mode restrictions belong to that relation. There is no permission primitive. The manager checks equality of the complete (H,D) return record, even if the application only needs part of it.

The context manager keeps an active ID, a monotonically increasing fresh ID and a continuation stack. Root starts at 0 with next ID 1. A local name resolves to (frame ID, local name). Shared IDs are independent of the active frame. The program cannot choose another frame's ID. Internal stacks occupy reserved namespaces.

* Enter checks depth, pushes the caller ID and continuation, checkpoints the transaction domain, then installs a fresh child ID.
* Commit releases the checkpoint and restores the exact suspended caller and continuation.
* Rollback restores the checkpoint and resumes the same way. The return value is a separate control payload.
* Root exit requires no suspended callers and closes the implicit root checkpoint according to the claimed outcome.

A retired ID is never reused. Its private cells can remain in the witness. The projection onto a caller's local history omits the entire child interval. This is why the caller can resume without copying its memory. Expect one continuation write on entry and one read on return, plus a marker operation per transaction domain. This assumes a bounded continuation payload. No work scales with allocated frame memory at the point of return.

[resolve](ZkEvm/IR/Resolve.lean) computes the unique frame annotation or fails on invalid control. [control_iff](ZkEvm/IR/Control.lean) proves that a cursor and a private continuation Stacklet check exactly the same annotations as the logical call stack. [family_iff](ZkEvm/IR/Family.lean) reduces quantification over all names to a finite product over the deduplicated touched names. The compiler uses typed sum positions as namespaces. Each position is fixed by the projection, so swapping two channels cannot justify a different reply.

## IR3 → IR2. Lower revert-KV

Use a current map, an undo stack of (key, old value) and a checkpoint stack of undo heights. For several stores sharing one transaction domain, use (store ID, key) as the map key and one log for the domain. Independent domains need independent markers.

A scoped write exchanges the old value for the new value in one map access and pushes the key and old value. A checkpoint pushes the undo height. Release pops a marker and retains the log while a parent is open. The last release can reset the log height. Restore pops a marker and replays inverse writes newest first down to that height, without logging them. Internal writes must be bound to the popped records.

The invariant recovers **every** saved map by undoing the suffix above its marker. For R reads, W scoped writes and U undone entries from an empty log, map traffic is R + W + U, at most R + 2W. Count W log pushes, U log pops and the markers separately. The [scheduled proof](ZkEvm/IR/Schedule.lean#L164-L184) allows one helper visit per inverse write.

[Log.correct](ZkEvm/IR/Journal.lean) compiles the snapshot semantics into three synchronized streams, the current map, private undo Stacklet and marker Stacklet. Ending with a nonempty marker stack fails the final height check. The IR4 boundary opens one root scope and closes it on exit. A failed child restores the scoped map while writes to ordinary KV persist.

[Log.cost](ZkEvm/IR/Cost.lean) bounds data-cell accesses **including both Stacklets** by R + 4W + M, where M counts saves, releases and restores including the root pair. Each write can pay for two immediate accesses and two future accesses. A restore consumes one undo cell and writes one old value per record. A release can discard remaining credit. This bound excludes metadata, boundary tokens and encoding costs.

## IR2 → IR1. Lower Stacklets

Each Stacklet starts empty. Maintain height h and the live prefix of a bottom-indexed RAMlet. For a replacement of x by y, check the top |x| cells in descending order, then write y bottom first beginning at h − |x|. Check underflow before subtraction. An application can impose a height limit separately. A peek reads one cell and a height check uses none. Stale words above the height are unobservable.

[Stack.correct](ZkEvm/IR/Stack.lean) handles arbitrary payload types, including saved contexts, key-value pairs and marker heights. [Stack.cost](ZkEvm/IR/Cost.lean) counts exactly |x| + |y| data accesses per replacement. Reset sets height to zero without an access. The height chain is checked locally by the emitted history. Encoding this chain in fixed-size physical components is a separate cost.

## IR1 → IR0. One tagged permutation

A RAMlet starts at a default value and hides its final contents. Ordinary KV binds both maps, preserves untouched keys and requires no ordering on keys. For each touched key supply a unique initial and final token. In Lean the support is computed by equality and deduplication. A circuit still has to justify support uniqueness and boundary authentication.

Each access consumes (namespace, key, previous time, old value) and produces (namespace, key, current time, new value). The previous time must be earlier. Reads require equal values. Each projected history fixes the access order. The namespace includes the resource kind and instance, with the frame ID for local resources. The choice of read, write or exchange is a local operation flag. Including that flag in token identity would prevent a read from consuming a write.

For each channel i let Sᵢ contain initial and issued tokens and Tᵢ contain consumed and final tokens. The central theorem is

    ⊎ᵢ tagᵢ(Sᵢ) = ⊎ᵢ tagᵢ(Tᵢ)   ⇔   ∀ i, Sᵢ = Tᵢ

where equality is multiset equality. Projecting a balanced union recovers each balance, including multiplicities. Conversely the independent witnesses concatenate. [Tagged.combine_iff](ZkEvm/Tagged.lean) proves the binary rule, which can be nested. [Tagged.resources_iff](ZkEvm/ResourceChannels.lean) instantiates it for KV, RAMlet and Stacklet together, with different key and value types allowed. The sum constructors are trusted tags in Lean. A physical encoding must enforce disjoint tags, canonical payloads and valid padding.

For Aᵢ accesses and Dᵢ distinct touched cells per channel, each side has Σᵢ(Aᵢ + Dᵢ) tokens. Sharing removes separate balance obligations. It does not reduce that token count. Compare field widths, padding and metadata traffic before choosing one physical table over several. A RAMlet request transfers one typed cell. Cell and continuation widths depend on the application.

## Joining control and resources

Control tickets carry local control, layout, component ID, clock and effect cursor. Each visit advances the clock and numbers its requests. This binds the resource projections to execution order even when rows are grouped by component.

[Program.target_iff](ZkEvm/IR/Program.lean) splits the single balance into tickets, ordered packets and the compiled resource channel. The proof uses the same numbered packet list for the component output and resource input. [Program.correct](ZkEvm/IR/Program.lean) then connects this target to the top-level program.

The [upstream adapter](Integration/Hierarchy.lean) provides three results.

* `boundedIR` gives soundness for any control capacity. Completeness follows when the selected visits fit.
* `linked_iff_fused` proves that the linked upstream predicate at a given capacity is equivalent to a single tagged balance with the same visit bounds.
* `hierarchy_iff` gives exact equivalence with existence of some finite control capacity. One successful source execution is enough.

The upstream program bounds visits per control component, including boot. The resource channel is checked at the private service boundary. It has no physical helper-row limit here. Encoding all auxiliary histories as bounded components, authenticating external state and implementing a concrete instruction set remain separate work.
