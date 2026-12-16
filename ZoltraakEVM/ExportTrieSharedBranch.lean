import ZkEvm.Circuit.TrieSharedBranch
import ZkEvm.Circuit.TrieSharedOpen
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let workers ← match (do return (← trieSharedOpenWorkers) ++ (← trieSharedBranchWorkers)) with
    | .ok workers => pure workers
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson workers).compress ++ "\n")
