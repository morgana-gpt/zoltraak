import ZkEvm.Circuit.Integers
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let (path, selection) ← match args with
    | [path] => pure (path,integerComponents)
    | [path,"copy-slices"] => pure (path,copySliceWorkers)
    | [path,"copy"] => pure (path, do
        return (← copyResourceComponents) ++ (← copySliceWorkers))
    | _ => throw (IO.userError "expected output path, optionally followed by copy or copy-slices")
  let circuits ← match selection with
    | .ok circuits => pure circuits
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson circuits).compress ++ "\n")
