# IR4 → IR3. Resolve ownership once

[IR4 commands](IR4.md) · [IR3 target](IR3.md) · [Implementation](../ZoltraakEVM/ZkEvm/IR/Context.lean#L71-L81) · [Equivalence proof](../ZoltraakEVM/ZkEvm/IR/Context.lean#L103-L111)

**Construction.** Given the commands of an execution, assign a fresh number to each frame when it starts. A **frame annotation** records the active frame on each request and the two frames involved in each call or return. Lean calls an annotated command a `Wire`. Removing its identifiers with `erase` must give back the original command.

A **projection** keeps the operations on one resource in their original order. For example, projecting onto a parent's RAMlet omits the child interval entirely. We combine the projections with `both`, so every history must pass. The resulting IR3 program and its token type form a [Bundle](../ZoltraakEVM/ZkEvm/IR/Family.lean#L8-L18).

**Theorem (lower43_iff).** For any given frame annotation, the annotated trace is legal exactly when the compiled IR3 product accepts. [Generation](../ZoltraakEVM/ZkEvm/IR/Resolve.lean#L64-L77) removes the need to guess the frame IDs.

| Request | IR3 destination |
|---|---|
| Cold field | RAMlet for the active frame |
| Named RAMlet or Stacklet | Corresponding resource for the active frame and name |
| Ordinary read or write | Shared KV history |
| Transactional read or write | Shared transaction history, wrapped in `act` |
| Enter or leave | Private continuation Stacklet and a transaction command |

## Representation and cost

The hot state crosses every component boundary. A cold request reads or writes a numbered field of the active frame, initially set to the boundary default. A local transition can initialize fields on entry. The control ticket carries no array of cold fields or Stacklet heights. A field used on nearly every step may be cheaper in `HotState`. Compare its contribution to every ticket against the cost of its projected cell history.

The legal transition relation binds the hot state saved on enter and determines how a resumed value affects the next hot state. Mode restrictions belong to that relation. There is no permission primitive. The manager checks equality of the complete `(HotState, Continuation)` return record, even if the application only needs part of it.

The context manager keeps an active ID, a monotonically increasing fresh ID and a continuation stack. Root starts at 0 with next ID 1. A local name resolves to (frame ID, local name). Shared IDs are independent of the active frame. The program cannot choose another frame's ID. Internal stacks occupy reserved namespaces.

* Enter checks depth, pushes the caller ID and continuation, checkpoints the transaction domain, then installs a fresh child ID.
* Commit releases the checkpoint and restores the exact suspended caller and continuation.
* Rollback restores the checkpoint and resumes the same way. The return value is a separate control payload.
* Root exit requires no suspended callers and closes the implicit root checkpoint according to the claimed outcome.

A retired ID is never reused. Its private cells can remain in the witness. The caller resumes without copying its memory. Expect one continuation write on entry and one read on return, plus a marker operation per transaction domain. This assumes a bounded continuation payload. No work scales with allocated frame memory at the point of return.

[resolve](../ZoltraakEVM/ZkEvm/IR/Resolve.lean) computes the unique frame annotation or fails on invalid control. [control_iff](../ZoltraakEVM/ZkEvm/IR/Control.lean) proves that a cursor and a private continuation Stacklet check exactly the same annotations as the logical call stack. [family_iff](../ZoltraakEVM/ZkEvm/IR/Family.lean) reduces quantification over all names to a finite product over the deduplicated touched names. The compiler uses typed sum positions as namespaces. Each position is fixed by the projection, so swapping two channels cannot justify a different reply.

[All levels](README.md)
