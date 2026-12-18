import ZkEvm.WordDsl.MemoryOpcodes
import ZkEvm.WordDsl.CopyResources

def main (arguments : List String) : IO Unit := do
  let sources := ZkEvm.WordDsl.MemoryOpcodes.components ++ ZkEvm.WordDsl.CopyResources.components
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-memory-resources [output.json]")
