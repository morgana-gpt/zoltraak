import ZkEvm.WordDsl.CallFault
import ZkEvm.WordDsl.CallAccessFault
import ZkEvm.WordDsl.CallPrepareZero
import ZkEvm.WordDsl.AccountDeclarations
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.Control

def main (arguments : List String) : IO Unit := do
  let sources ← match do
      return (← ZkEvm.WordDsl.CallFault.components) ++
        ZkEvm.WordDsl.CallAccessFault.components ++ (← ZkEvm.WordDsl.CallPrepareZero.components) ++
        #[← ZkEvm.WordDsl.AccountDeclarations.warmth 1,ZkEvm.WordDsl.Control.halt true] ++
        ZkEvm.WordDsl.Memory.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
