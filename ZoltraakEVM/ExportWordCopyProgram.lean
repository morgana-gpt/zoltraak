import ZkEvm.WordDsl.CopyOpcodes
import ZkEvm.WordDsl.CopyResources

def main (arguments : List String) : IO Unit := do
  let clients ← match ZkEvm.WordDsl.CopyOpcodes.components with
    | .ok sources => pure sources
    | .error error => throw (IO.userError error)
  let sources := ZkEvm.WordDsl.Memory.components ++ ZkEvm.WordDsl.CopyResources.components ++ clients
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-copy-program [output.json]")
