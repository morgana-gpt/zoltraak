import ZkEvm.WordDsl.CallDelegationZero
import ZkEvm.WordDsl.CallEmptyCode
import ZkEvm.WordDsl.CallDepthSoftFailure
import ZkEvm.WordDsl.CodeLoading
import ZkEvm.WordDsl.CodeFinalization
import ZkEvm.WordDsl.Environment
import ZkEvm.WordDsl.CallPrepareZero
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.CallResolutionZero
import ZkEvm.WordDsl.CallEntryZero
import ZkEvm.WordDsl.AccountDeclarations
import ZkEvm.WordDsl.JournalDeclarations
import ZkEvm.WordDsl.FrameReturn
import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.ResourceDeclarations

def main (arguments : List String) : IO Unit := do
  let sources ← match do
      return ZkEvm.WordDsl.CallDelegationZero.components ++ (← ZkEvm.WordDsl.CallEmptyCode.components) ++ (← ZkEvm.WordDsl.CallDepthSoftFailure.components) ++ ZkEvm.WordDsl.CodeLoading.components ++ ZkEvm.WordDsl.CodeFinalization.components ++ (← ZkEvm.WordDsl.CallPrepareZero.components) ++ ZkEvm.WordDsl.CallResolutionZero.components ++ #[ZkEvm.WordDsl.Memory.empty,ZkEvm.WordDsl.Memory.within,ZkEvm.WordDsl.Memory.grow,
        ← ZkEvm.WordDsl.CallEntryZero.source,← ZkEvm.WordDsl.CallEntryZero.delegate,
        ← ZkEvm.WordDsl.Environment.source,← ZkEvm.WordDsl.ResourceDeclarations.batch 1,
        ZkEvm.WordDsl.ColdFrameDeclarations.source,
        ← ZkEvm.WordDsl.AccountDeclarations.accounts 1,
        ← ZkEvm.WordDsl.AccountDeclarations.warmth 1,
        ZkEvm.WordDsl.JournalDeclarations.headAnchor,
        ZkEvm.WordDsl.JournalDeclarations.rowAnchor,
        ← ZkEvm.WordDsl.JournalDeclarations.batch 1,
        ← ZkEvm.WordDsl.FrameReturn.start true,← ZkEvm.WordDsl.FrameReturn.start false,
        ZkEvm.WordDsl.FrameReturn.afterRollback,ZkEvm.WordDsl.Journal.done,
        ZkEvm.WordDsl.Control.halt false,ZkEvm.WordDsl.Control.halt true,
        ZkEvm.WordDsl.ResourceDeclarations.anchor] with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
