import ZkEvm.Circuit.RootCreationEntry
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let components ← match (do
      return (← rootCallResolutionWorkers) ++ (← rootCallEffectsWorkers) ++
        (← rootFrameWorkers) ++ (← rootCreationEntryWorkers) : Except String (Array NamedCircuit)) with
    | .ok components => pure components
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson components).compress ++ "\n")
