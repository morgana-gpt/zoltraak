import ZkEvm.WordDsl.StorageReads
import ZkEvm.WordDsl.Control

def main (arguments : List String) : IO Unit := do
  let sources := ZkEvm.WordDsl.StorageReads.components.push (ZkEvm.WordDsl.Control.halt false)
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-storage-reads [output.json]")
