import ZkEvm.WordDsl.KvDeclarations
import ZkEvm.WordDsl.StorageReads
import ZkEvm.WordDsl.StorageWrites
import ZkEvm.WordDsl.PersistentStore
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.JournalDeclarations

def main (arguments : List String) : IO Unit := do
  let kv ← match ZkEvm.WordDsl.KvDeclarations.components with
    | .ok sources => pure sources
    | .error error => throw (IO.userError error)
  let journal ← match ZkEvm.WordDsl.JournalDeclarations.components with
    | .ok sources => pure sources
    | .error error => throw (IO.userError error)
  let sources := kv ++ ZkEvm.WordDsl.StorageReads.components ++ ZkEvm.WordDsl.StorageWrites.components ++
    ZkEvm.WordDsl.PersistentStore.components ++ #[ZkEvm.WordDsl.Control.halt false] ++ journal
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "output.json")
