import ZkEvm.Circuit.Copy
open ZkEvm.Circuit Std.Tactic.BVDecide

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let definition ← match (do
    pure ({
      name := "copy_window_current"
      circuit := ← lower #[256,256,64]
        (copyWordWindow (.var 0) (.var 1) (.extract 0 5 (scalarInput 2)))} : NamedCircuit)
      : Except String NamedCircuit) with
    | .ok definition => pure definition
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson definition).compress ++ "\n")
