import ZkEvm.Circuit.EcrecoverPrecompile

open ZkEvm.Circuit

def main (arguments : List String) : IO Unit := do
  let [path] := arguments | throw (IO.userError "expected focused output path")
  let components ← match ecrecoverPrecompileWorkers with
    | .ok components => pure components
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson components).compress ++ "\n")
