import ZkEvm.WordDsl.SourceFault

def main (arguments : List String) : IO Unit := do
  let sources ← match ZkEvm.WordDsl.SourceFault.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
