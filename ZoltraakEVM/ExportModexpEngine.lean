import ZkEvm.Circuit.ModexpEngine
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let (path, onlyHead) ← match args with
    | [path] => pure (path, false)
    | [path, "head"] => pure (path, true)
    | _ => throw (IO.userError "expected output path and optional head selector")
  let result := if onlyHead then do return #[← modexpExponentNativeHead] else modexpEngineComponents
  let components ← match result with
    | .ok components => pure components
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson components).compress ++ "\n")
