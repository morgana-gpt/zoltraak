import ZkEvm.Circuit.RootFrame
import ZkEvm.Circuit.RootNative
import ZkEvm.Circuit.RootInputHistory
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let result := do
    let mut components ← callColdDeclarationWorkers
    components := components ++ #[← rootFrameInitialize false,← rootLaunchNative,
      ← rootHaltAdapter,← rootInputDeclare]
    return components
  let components ← match result with
    | .ok components => pure components
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson components).compress ++ "\n")
