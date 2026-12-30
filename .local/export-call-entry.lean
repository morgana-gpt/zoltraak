import ZkEvm.WordDsl.CallEntryZero
import ZkEvm.WordDsl.FrameReturn
import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.ResourceDeclarations

def main (arguments : List String) : IO Unit := do
  let entry ← match ZkEvm.WordDsl.CallEntryZero.source with
    | .ok source => pure source
    | .error message => throw (IO.userError message)
  let success ← match ZkEvm.WordDsl.FrameReturn.start true with
    | .ok source => pure source
    | .error message => throw (IO.userError message)
  let failure ← match ZkEvm.WordDsl.FrameReturn.start false with
    | .ok source => pure source
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson #[entry,
      ZkEvm.WordDsl.ColdFrameDeclarations.source,success,failure,
      ZkEvm.WordDsl.FrameReturn.afterRollback,ZkEvm.WordDsl.Journal.done,
      ZkEvm.WordDsl.Control.halt false,ZkEvm.WordDsl.Control.halt true,
      ZkEvm.WordDsl.ResourceDeclarations.anchor]).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
