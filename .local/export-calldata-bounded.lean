import ZkEvm.WordDsl.Calldata

def main (arguments : List String) : IO Unit := do
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson ZkEvm.WordDsl.Calldata.components).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
