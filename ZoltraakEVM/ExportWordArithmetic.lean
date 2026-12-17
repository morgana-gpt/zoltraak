import ZkEvm.Experimental.ArithmeticExport

def main (arguments : List String) : IO Unit := do
  let json := Lean.toJson ZkEvm.Experimental.ArithmeticExport.components
  match arguments with
  | [] => IO.println json.compress
  | [path] => IO.FS.writeFile path (json.compress ++ "\n")
  | _ => throw (IO.userError "usage: export-word-arithmetic [output.json]")
