import ZkEvm.WordDsl.CallEmptyCode
import ZkEvm.WordDsl.CallDepthSoftFailure
import ZkEvm.WordDsl.CallPrepareZero
import ZkEvm.WordDsl.CallResolutionZero
import ZkEvm.WordDsl.AccountDeclarations
import ZkEvm.WordDsl.JournalDeclarations
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.Control

def main (arguments : List String) : IO Unit := do
  let sources ← match do
      return (← ZkEvm.WordDsl.CallEmptyCode.components) ++
        (← ZkEvm.WordDsl.CallDepthSoftFailure.components) ++
        (← ZkEvm.WordDsl.CallPrepareZero.components) ++ ZkEvm.WordDsl.CallResolutionZero.components ++ #[
        ← ZkEvm.WordDsl.AccountDeclarations.accounts 1,← ZkEvm.WordDsl.AccountDeclarations.warmth 1,
        ZkEvm.WordDsl.JournalDeclarations.headAnchor,ZkEvm.WordDsl.JournalDeclarations.rowAnchor,
        ← ZkEvm.WordDsl.JournalDeclarations.batch 1,
        ZkEvm.WordDsl.Memory.empty,ZkEvm.WordDsl.Memory.within,ZkEvm.WordDsl.Memory.grow,
        ZkEvm.WordDsl.Control.halt false,ZkEvm.WordDsl.Control.halt true] with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
