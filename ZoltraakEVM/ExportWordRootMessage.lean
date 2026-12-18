import ZkEvm.WordDsl.RootMessage

def main (arguments : List String) : IO Unit := do
  let text := (Lean.toJson ZkEvm.WordDsl.RootMessage.components).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-root-message [output.json]")
