import ZkEvm.WordDsl.ArithmeticLibrary
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.Stack
import ZkEvm.WordDsl.HotGetters
import ZkEvm.WordDsl.Environment
import ZkEvm.WordDsl.Jump
import ZkEvm.WordDsl.Push
import ZkEvm.WordDsl.CompletedControlFault
import ZkEvm.WordDsl.IndexedEnvironment
import ZkEvm.WordDsl.SourceFault
import ZkEvm.WordDsl.Calldata
import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.FrameExit
import ZkEvm.WordDsl.FrameReturn
import ZkEvm.WordDsl.FrameExitMemoryFailure

def main (arguments : List String) : IO Unit := do
  let getterSources ← match ZkEvm.WordDsl.HotGetters.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let environmentSources ← match ZkEvm.WordDsl.Environment.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let completedControlFaultSources ← match ZkEvm.WordDsl.CompletedControlFault.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let sourceFaultSources ← match ZkEvm.WordDsl.SourceFault.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let journalSources ← match ZkEvm.WordDsl.Journal.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let frameExitSources ← match ZkEvm.WordDsl.FrameExit.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let frameReturnSources ← match ZkEvm.WordDsl.FrameReturn.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let frameMemoryFaultSources ← match ZkEvm.WordDsl.FrameExitMemoryFailure.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let sources := (ZkEvm.WordDsl.ArithmeticLibrary.components.push ZkEvm.WordDsl.Memory.grow) ++
    ZkEvm.WordDsl.Control.components ++ ZkEvm.WordDsl.Stack.components ++ getterSources ++ environmentSources ++ ZkEvm.WordDsl.Jump.components ++ ZkEvm.WordDsl.Push.components ++ completedControlFaultSources ++ ZkEvm.WordDsl.IndexedEnvironment.components ++ sourceFaultSources ++ ZkEvm.WordDsl.Calldata.components ++ journalSources ++ frameExitSources ++ frameReturnSources ++ frameMemoryFaultSources
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-dsl [output.json]")
