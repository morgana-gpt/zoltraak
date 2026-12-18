import ZkEvm.WordDsl.ResourceDeclarations

def main (arguments : List String) : IO Unit := do
  let sources ← match ZkEvm.WordDsl.ResourceDeclarations.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-declarations [output.json]")
