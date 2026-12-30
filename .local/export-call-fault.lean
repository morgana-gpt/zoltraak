import ZkEvm.WordDsl.CallFault
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.Control

def main (arguments : List String) : IO Unit := do
  let sources ← match do
      return (← ZkEvm.WordDsl.CallFault.components) ++ #[
        ZkEvm.WordDsl.Memory.quoteEmpty,ZkEvm.WordDsl.Memory.quoteWithin,
        ZkEvm.WordDsl.Memory.quoteGrow,ZkEvm.WordDsl.Memory.quoteUnfunded,
        ZkEvm.WordDsl.Memory.quoteGeometry,ZkEvm.WordDsl.Control.halt true] with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
