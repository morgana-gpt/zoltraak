import ZkEvm.WordDsl.PackedArithmetic

def main (arguments : List String) : IO Unit := do
  let text := (Lean.toJson ZkEvm.WordDsl.PackedArithmetic.components).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-dsl [output.json]")
