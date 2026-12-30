import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.FrameExit
import ZkEvm.WordDsl.FrameReturn
import ZkEvm.WordDsl.Memory

private def unwrap (value : Except String (Array ZkEvm.WordDsl.Source)) : IO (Array ZkEvm.WordDsl.Source) :=
  match value with
  | .ok sources => pure sources
  | .error message => throw (IO.userError message)

def main (arguments : List String) : IO Unit := do
  let directory ← match arguments with
    | [directory] => pure directory
    | _ => throw (IO.userError "expected an output directory")
  let journal ← unwrap ZkEvm.WordDsl.Journal.components
  let exits ← unwrap ZkEvm.WordDsl.FrameExit.components
  let returns ← unwrap ZkEvm.WordDsl.FrameReturn.components
  for (suffix,sources) in [
      ("journal",journal),
      ("frame-exit",exits ++ ZkEvm.WordDsl.Memory.components),
      ("frame-return",returns)] do
    IO.FS.writeFile s!"{directory}/word-dsl-v2-{suffix}.json" ((Lean.toJson sources).compress ++ "\n")
