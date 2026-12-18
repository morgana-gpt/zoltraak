import ZkEvm.WordDsl.CopyProtocol

/-! Explicit frame/return messages shared by direct clients. A halt owns
an immutable returned RAM slice (owner, offset, length); status 0 succeeds,
status 1 reverts and status 2 fails exceptionally. Saved parent execution
control uses CopyProtocol's packed hot carrier, never separate gas/height/
paid-extent coordinates.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.FrameProtocol
private def literal := Expr.literal

def halt (run frame clock status gas owner offset length : Expr) : Array Expr :=
  #[literal 16,run,frame,clock,status,gas,owner,offset,length]

end ZkEvm.WordDsl.FrameProtocol
