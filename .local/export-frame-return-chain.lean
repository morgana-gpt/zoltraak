import ZkEvm.WordDsl.FrameReturn
import ZkEvm.WordDsl.FrameExit
import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.CopyResources
import ZkEvm.WordDsl.Control

def main (arguments : List String) : IO Unit := do
  let frames ← match ZkEvm.WordDsl.FrameReturn.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let journal ← match ZkEvm.WordDsl.Journal.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let exit ← match ZkEvm.WordDsl.FrameExit.source .empty with
    | .ok source => pure source
    | .error message => throw (IO.userError message)
  let failedExit ← match ZkEvm.WordDsl.FrameExit.stackFailure with
    | .ok source => pure source
    | .error message => throw (IO.userError message)
  let sources := frames ++ journal ++ #[exit,failedExit,ZkEvm.WordDsl.CopyResources.sliceDone,
    ZkEvm.WordDsl.CopyResources.resume,ZkEvm.WordDsl.Control.halt false,ZkEvm.WordDsl.Control.halt true]
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
