import ZkEvm.WordDsl.ImmutableInputDeclarations

def main (arguments : List String) : IO Unit := do
  let sources ← match ZkEvm.WordDsl.ImmutableInputDeclarations.components with
    | .ok sources => pure sources
    | .error error => throw (IO.userError error)
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-immutable-inputs [output.json]")
