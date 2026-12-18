import ZkEvm.WordDsl.StorageReads
import ZkEvm.WordDsl.StorageWrites
import ZkEvm.WordDsl.Control

def main (arguments : List String) : IO Unit := do
  let sources := ZkEvm.WordDsl.StorageReads.components ++ ZkEvm.WordDsl.StorageWrites.components ++
    #[ZkEvm.WordDsl.Control.halt false]
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-storage-program [output.json]")
