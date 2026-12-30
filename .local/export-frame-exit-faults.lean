import ZkEvm.WordDsl.FrameExit
import ZkEvm.WordDsl.FrameExitMemoryFailure
import ZkEvm.WordDsl.Memory

def main (arguments : List String) : IO Unit := do
  let first ← match ZkEvm.WordDsl.FrameExit.stackFailure with
    | .ok source => pure source
    | .error message => throw (IO.userError message)
  let second ← match ZkEvm.WordDsl.FrameExitMemoryFailure.source with
    | .ok source => pure source
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson (#[first,second] ++ ZkEvm.WordDsl.Memory.components)).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
