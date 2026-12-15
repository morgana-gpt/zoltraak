import ZkEvm.Circuit.Calldata
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let circuits ← match calldataComponents with
    | .ok circuits => pure circuits
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson circuits).compress ++ "\n")
