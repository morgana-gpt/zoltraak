import ZkEvm.WordDsl.LogOpcodes
import ZkEvm.WordDsl.CopyResources
import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.JournalDeclarations
import ZkEvm.WordDsl.ResourceDeclarations

/-- Focused source export only. Initial count/head/scratch authority is not
introduced by exporting these declarations or the conditional LOG clients. -/
def main (arguments : List String) : IO Unit := do
  let sources ← match (do
      let logs ← ZkEvm.WordDsl.LogOpcodes.components
      let journal ← ZkEvm.WordDsl.Journal.components
      let journalDeclarations ← ZkEvm.WordDsl.JournalDeclarations.components
      let scratch ← ZkEvm.WordDsl.ResourceDeclarations.components
      pure (logs ++ ZkEvm.WordDsl.Memory.components ++
        ZkEvm.WordDsl.CopyResources.components ++ journal ++ journalDeclarations ++ scratch)) with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
