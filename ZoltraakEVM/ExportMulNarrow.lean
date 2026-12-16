import ZkEvm.Circuit.Integers
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let components ← match integerComponents with
    | .ok components => pure (components.filter (fun component =>
        component.name == "opcode_2_variant_1" || component.name == "opcode_2_variant_2" ||
        component.name == "opcode_2_pessimistic"))
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson components).compress ++ "\n")
