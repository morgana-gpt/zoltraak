# Contexts and resource lowerings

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

These are semantic interfaces. A compiler can emit the shared argument directly from IR2. It need not carry each intermediate representation through the execution context.

## IR4 → IR3. Resolve ownership once

The context manager keeps an active ID, a monotonically increasing fresh ID and a continuation stack. Root starts at 0 with next ID 1. A local name resolves to (frame ID, local name). Shared IDs are independent of the active frame. The program cannot choose another frame's ID. Internal stacks occupy reserved namespaces.

* Enter checks depth, pushes the caller ID and continuation, checkpoints the transaction domain, then installs a fresh child ID.
* Commit releases the checkpoint and restores the exact suspended caller and continuation.
* Rollback restores the checkpoint and resumes the same way. The return value is a separate control payload.
* Root exit requires no suspended callers and closes the implicit root checkpoint according to the claimed outcome.

A retired ID is never reused. Its private cells can remain in the witness. The projection onto a caller's local history omits the entire child interval. This is why the caller can resume without copying its memory. Expect one continuation write on entry and one read on return, plus a marker operation per transaction domain. This assumes a bounded continuation payload. No work scales with allocated frame memory at the point of return.

[Context](ZkEvm/Context.lean) checks explicit frame events. [FrameLocal](ZkEvm/FrameLocal.lean) and [Machine.split](ZkEvm/Machine.lean) justify projection. A standalone compiler from implicit local names to these explicit events remains to be proved. The existing machine has a fixed resource family.

## IR3 → IR2. Lower revert-KV

Use a current map, an undo stack of (key, old value) and a checkpoint stack of undo heights. For several stores sharing one transaction domain, use (store ID, key) as the map key and one log for the domain. Independent domains need independent markers.

A scoped write reads the old value, pushes it, then writes the new value. A checkpoint pushes the undo height. Release pops a marker and retains the log while a parent is open. The last release can reset the log height. Restore pops a marker and replays inverse writes newest first down to that height, without logging them. Internal writes must be bound to the popped records.

The invariant recovers **every** saved map by undoing the suffix above its marker. For R reads, W scoped writes and U undone entries from an empty log, map traffic is R + 2W + U, at most R + 3W. Count W log pushes, U log pops and the markers separately. A long restore needs helper visits or a separate expansion argument.

[Journal.correct](ZkEvm/JournalProof.lean) proves snapshot equivalence. [Journal.cost](ZkEvm/ResourceCost.lean) proves the amortized map bound. The book is still represented by lists. Compiling the log and markers to explicit, private Stacklets requires a further proof, including reset and capacity. The application stack's 1024-word limit does not justify a limit on undo entries.

## IR2 → IR1. Lower Stacklets

Each Stacklet starts empty. Maintain height h and the live prefix of a bottom-indexed RAMlet. For a replacement of x by y, check the top |x| cells in descending order, then write y bottom first beginning at h − |x|. Check underflow before subtraction and bound the new height. A peek reads one cell and a height check uses none. Stale words above the height are unobservable.

[StackRam.correct](ZkEvm/StackRam.lean) proves the history law for the archive's word stack. [StackRam.cost](ZkEvm/ResourceCost.lean) gives exactly |x| + |y| accesses. In a fused implementation the component issues these cell tokens directly. The height must still be authenticated across visits. It can live in a per-stack metadata history instead of growing the control tuple by one field per stack. The metadata placement and its cost remain open.

## IR1 → IR0. One tagged permutation

A RAMlet starts at a default value and hides its final contents. Ordinary KV binds both maps, preserves untouched keys and requires no ordering on keys. For each touched key supply a unique initial and final token. In Lean the support is computed by equality and deduplication. A circuit still has to justify support uniqueness and boundary authentication.

Each access consumes (namespace, key, previous time, old value) and produces (namespace, key, current time, new value). The previous time must be earlier. Reads require equal values. Each projected history fixes the access order. The namespace includes the resource kind and instance, with the frame ID for local resources. Read versus write is a local operation flag. Including that flag in token identity would prevent a read from consuming a write.

For each channel i let Sᵢ contain initial and issued tokens and Tᵢ contain consumed and final tokens. The central theorem is

    ⊎ᵢ tagᵢ(Sᵢ) = ⊎ᵢ tagᵢ(Tᵢ)   ⇔   ∀ i, Sᵢ = Tᵢ

where equality is multiset equality. Projecting a balanced union recovers each balance, including multiplicities. Conversely the independent witnesses concatenate. [Tagged.combine_iff](ZkEvm/Tagged.lean) proves the binary rule, which can be nested. [Tagged.resources_iff](ZkEvm/ResourceChannels.lean) instantiates it for KV, RAMlet and Stacklet together, with different key and value types allowed. The sum constructors are trusted tags in Lean. A physical encoding must enforce disjoint tags, canonical payloads and valid padding.

For Aᵢ accesses and Dᵢ distinct touched cells per channel, each side has Σᵢ(Aᵢ + Dᵢ) tokens. Sharing removes separate balance obligations. It does not reduce that token count. Compare field widths, padding and metadata traffic before choosing one physical table over several. The current byte RAM costs one access per byte. Whole-object cells and continuations can have variable-size payloads.

## Joining control and resources

Control tickets carry local control, layout, component ID, clock and effect cursor. Each visit advances the clock and numbers its requests. This binds the resource projections to execution order even when rows are grouped by component.

[Integration.lowerIR](Integration/Evm.lean) links the existing control program to separately checked budgeted histories. Soundness holds at any control capacity and completeness requires the selected visits to fit. The new tagged theorem operates on fixed histories. The next composition step is to bind every channel to the projections of one ticket-ordered trace, then prove equivalence to the existing service predicate. Translating that combined argument to bounded physical components and measuring the width of the encoding remain open.
