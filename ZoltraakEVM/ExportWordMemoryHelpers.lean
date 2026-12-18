import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.Copy

def main (arguments : List String) : IO Unit := do
  let sources := ZkEvm.WordDsl.Memory.components ++ ZkEvm.WordDsl.Copy.components
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-memory-helpers [output.json]")
