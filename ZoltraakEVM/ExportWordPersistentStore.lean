import ZkEvm.WordDsl.PersistentStore
import ZkEvm.WordDsl.Control

def main (arguments : List String) : IO Unit := do
  let sources := ZkEvm.WordDsl.PersistentStore.components.push (ZkEvm.WordDsl.Control.halt false)
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-persistent-store [output.json]")
