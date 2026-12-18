import ZkEvm.WordDsl.CallEmptyTouch
import ZkEvm.WordDsl.CallEmptyCode
import ZkEvm.WordDsl.CallDepthSoftFailure
import ZkEvm.WordDsl.CallPrepareZero
import ZkEvm.WordDsl.AccountDeclarations
import ZkEvm.WordDsl.JournalDeclarations
import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.HotGetters
import ZkEvm.WordDsl.Push
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.RootMessage

def main (arguments : List String) : IO Unit := do
  let sources ← match do
      return (← ZkEvm.WordDsl.CallEmptyTouch.components) ++
        (← ZkEvm.WordDsl.CallEmptyCode.components) ++
        (← ZkEvm.WordDsl.CallDepthSoftFailure.components) ++
        (← ZkEvm.WordDsl.CallPrepareZero.components) ++ #[
        ← ZkEvm.WordDsl.AccountDeclarations.accounts 1,
        ← ZkEvm.WordDsl.AccountDeclarations.warmth 1,
        ← ZkEvm.WordDsl.AccountDeclarations.lifecycle 1,
        ZkEvm.WordDsl.JournalDeclarations.headAnchor,
        ZkEvm.WordDsl.JournalDeclarations.rowAnchor,
        ← ZkEvm.WordDsl.JournalDeclarations.batch 1,
        ← ZkEvm.WordDsl.HotGetters.source] ++
        (← ZkEvm.WordDsl.Journal.components) ++ ZkEvm.WordDsl.Control.components ++
        ZkEvm.WordDsl.Push.components ++ ZkEvm.WordDsl.Memory.components ++
        ZkEvm.WordDsl.RootMessage.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
