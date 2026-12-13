# IR4 → IR3. Resolve ownership once

[IR4 commands](IR4-description.md) · [IR3 target](IR3-description.md) · [Implementation](../ZoltraakEVM/ZkEvm/IR/Context.lean#L70-L79) · [Equivalence proof](../ZoltraakEVM/ZkEvm/IR/Context.lean#L99-L106)

For any given frame annotation, the annotated trace is legal exactly when the compiled IR3 product accepts. The annotation must erase to the original commands. [Generation](../ZoltraakEVM/ZkEvm/IR/Resolve.lean#L61-L76) removes the need to guess the frame IDs.

| Request | IR3 destination |
|---|---|
| Cold field | RAMlet for the active frame |
| Named RAMlet or Stacklet | Corresponding resource for the active frame and name |
| Ordinary read or write | Shared KV history |
| Transactional read or write | Shared transaction history, wrapped in `act` |
| Enter or leave | Private continuation Stacklet and a transaction command |

## Representation and cost

The application chooses the hot state H, continuation D, cold cell C, key K and value V. The hot state crosses every component boundary. A cold request reads or writes a numbered field of the active frame, initially set to the boundary default. A local transition can initialize fields on entry. The control ticket carries no array of cold fields or Stacklet heights. A field used on nearly every step may be cheaper in H. Compare its contribution to every ticket against the cost of its projected cell history.

The legal transition relation binds the hot state saved on enter and determines how a resumed value affects the next hot state. Mode restrictions belong to that relation. There is no permission primitive. The manager checks equality of the complete (H,D) return record, even if the application only needs part of it.

The context manager keeps an active ID, a monotonically increasing fresh ID and a continuation stack. Root starts at 0 with next ID 1. A local name resolves to (frame ID, local name). Shared IDs are independent of the active frame. The program cannot choose another frame's ID. Internal stacks occupy reserved namespaces.

* Enter checks depth, pushes the caller ID and continuation, checkpoints the transaction domain, then installs a fresh child ID.
* Commit releases the checkpoint and restores the exact suspended caller and continuation.
* Rollback restores the checkpoint and resumes the same way. The return value is a separate control payload.
* Root exit requires no suspended callers and closes the implicit root checkpoint according to the claimed outcome.

A retired ID is never reused. Its private cells can remain in the witness. The projection onto a caller's local history omits the entire child interval. This is why the caller can resume without copying its memory. Expect one continuation write on entry and one read on return, plus a marker operation per transaction domain. This assumes a bounded continuation payload. No work scales with allocated frame memory at the point of return.

[resolve](../ZoltraakEVM/ZkEvm/IR/Resolve.lean) computes the unique frame annotation or fails on invalid control. [control_iff](../ZoltraakEVM/ZkEvm/IR/Control.lean) proves that a cursor and a private continuation Stacklet check exactly the same annotations as the logical call stack. [family_iff](../ZoltraakEVM/ZkEvm/IR/Family.lean) reduces quantification over all names to a finite product over the deduplicated touched names. The compiler uses typed sum positions as namespaces. Each position is fixed by the projection, so swapping two channels cannot justify a different reply.

[All levels](README.md)
