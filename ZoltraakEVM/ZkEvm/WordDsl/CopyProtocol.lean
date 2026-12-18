import ZkEvm.WordDsl

/-! Shared copy-engine message constructors. A whole-copy ticket identifies
the saved execution control. Each nonempty subjob uses its starting clock as
its own ticket. Only whole-copy completion may restore execution control.
All arguments below are explicit source expressions.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CopyProtocol
private def literal := Expr.literal

/-- Low-to-high widths: namespace3, byte offset5, target index21,
remaining full words21, direction1, then thirteen zero bits. -/
def packedFields (space byteOffset targetIndex remaining backward : Expr) : Expr :=
  space.xor ((byteOffset.scale 8).xor ((targetIndex.scale (2 ^ 8)).xor
    ((remaining.scale (2 ^ 29)).xor (backward.scale (2 ^ 50)))))

def fullCursor (run clock sourceOwner sourceIndex targetOwner packed ticket : Expr) : Array Expr :=
  #[literal 3, run, clock, sourceOwner, sourceIndex, targetOwner, packed, ticket]

def completion (run ticket clock : Expr) : Array Expr := #[literal 6, run, ticket, clock]

def fragmentRequest (run ticket clock space sourceOwner sourceIndex sourceOffset
    targetOwner targetIndex targetOffset count valid : Expr) : Array Expr :=
  #[literal 19, run, ticket, clock, space, sourceOwner, sourceIndex, sourceOffset,
    targetOwner, targetIndex, targetOffset, count, valid]

def sliceCursor (run ticket clock space sourceOwner sourceAddress targetOwner targetAddress remaining valid backward : Expr) : Array Expr :=
  #[literal 17, run, ticket, clock, space, sourceOwner, sourceAddress, targetOwner,
    targetAddress, remaining, valid, backward]

def pendingCursor (run jobTicket wholeTicket space sourceOwner sourceAddress targetOwner targetAddress remaining valid backward : Expr) : Array Expr :=
  #[literal 18, run, jobTicket, wholeTicket, space, sourceOwner, sourceAddress,
    targetOwner, targetAddress, remaining, valid, backward]

def zeroCursor (run ticket clock targetOwner targetIndex remaining : Expr) : Array Expr :=
  #[literal 20, run, ticket, clock, targetOwner, targetIndex, remaining]

/-- Canonical packed hot replaces legacy separate gas/height/extent fields.
The complete 64-bit hot word is retained; only completion supplies time. -/
def savedControl (run ticket dispatch frame code pc hot codeSize : Expr) : Array Expr :=
  #[literal 7, run, ticket, dispatch, frame, code, pc, hot, codeSize]

end ZkEvm.WordDsl.CopyProtocol
