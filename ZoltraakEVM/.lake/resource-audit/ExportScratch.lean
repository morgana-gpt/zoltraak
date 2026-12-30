import ZkEvm.Circuit.Declarations
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let declarations ← match scratchDeclarationWorkers with
    | .ok declarations => pure declarations
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson declarations).compress ++ "\n")
