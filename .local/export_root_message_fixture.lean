import ZkEvm.WordDsl.RootMessage
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.FrameExit
import ZkEvm.WordDsl.Journal

def main (arguments : List String) : IO Unit := do
  let sources ← match ZkEvm.WordDsl.Journal.components with
    | .error error => throw (IO.userError error)
    | .ok journal => do
      let empty ← match ZkEvm.WordDsl.FrameExit.source .empty with
        | .error error => throw (IO.userError error)
        | .ok source => pure source
      let within ← match ZkEvm.WordDsl.FrameExit.source .within with
        | .error error => throw (IO.userError error)
        | .ok source => pure source
      pure (ZkEvm.WordDsl.RootMessage.components ++
        #[ZkEvm.WordDsl.Control.halt false, ZkEvm.WordDsl.Control.halt true, empty, within] ++ journal)
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-root-message-fixture output.json")
