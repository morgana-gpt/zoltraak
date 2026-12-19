import ZkEvm.WordDsl.ArithmeticLibrary
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.Copy
import ZkEvm.WordDsl.ResourceDeclarations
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
import ZkEvm.WordDsl.MemoryOpcodes
import ZkEvm.WordDsl.CopyResources
import ZkEvm.WordDsl.StorageReads
import ZkEvm.WordDsl.Journal
import ZkEvm.WordDsl.FrameExit
import ZkEvm.WordDsl.CopyOpcodes
import ZkEvm.WordDsl.StorageWrites
import ZkEvm.WordDsl.FrameReturn
import ZkEvm.WordDsl.JournalDeclarations
import ZkEvm.WordDsl.PersistentStore
import ZkEvm.WordDsl.FrameExitMemoryFailure
import ZkEvm.WordDsl.ImmutableInputDeclarations
import ZkEvm.WordDsl.KvDeclarations
import ZkEvm.WordDsl.CodeLoading
import ZkEvm.WordDsl.CodeFinalization
import ZkEvm.WordDsl.CallEntryZero
import ZkEvm.WordDsl.ColdFrameDeclarations
import ZkEvm.WordDsl.AccountDeclarations
import ZkEvm.WordDsl.Keccak
import ZkEvm.WordDsl.CallResolutionZero
import ZkEvm.WordDsl.CallPrepareZero
import ZkEvm.WordDsl.CallFault
import ZkEvm.WordDsl.CallAccessFault
import ZkEvm.WordDsl.RootMessage
import ZkEvm.WordDsl.AccountReads
import ZkEvm.WordDsl.CallDepthSoftFailure
import ZkEvm.WordDsl.CallEmptyCode
import ZkEvm.WordDsl.ExternalCodeCopy
import ZkEvm.WordDsl.CallDelegationZero
import ZkEvm.WordDsl.SpongeBE
import ZkEvm.WordDsl.Sha3
import ZkEvm.WordDsl.CallEmptyTouch
import ZkEvm.WordDsl.TransactionHeaderLibrary
import ZkEvm.WordDsl.LogOpcodes

def main (arguments : List String) : IO Unit := do
  let getterSources ← match ZkEvm.WordDsl.HotGetters.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let environmentSources ← match ZkEvm.WordDsl.Environment.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let declarationSources ← match ZkEvm.WordDsl.ResourceDeclarations.components with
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
  let copyOpcodeSources ← match ZkEvm.WordDsl.CopyOpcodes.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let frameReturnSources ← match ZkEvm.WordDsl.FrameReturn.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let journalDeclarationSources ← match ZkEvm.WordDsl.JournalDeclarations.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let frameMemoryFaultSources ← match ZkEvm.WordDsl.FrameExitMemoryFailure.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let immutableInputSources ← match ZkEvm.WordDsl.ImmutableInputDeclarations.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let kvDeclarationSources ← match ZkEvm.WordDsl.KvDeclarations.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let callEntrySources ← match ZkEvm.WordDsl.CallEntryZero.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let accountDeclarationSources ← match ZkEvm.WordDsl.AccountDeclarations.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let callPreparationSources ← match ZkEvm.WordDsl.CallPrepareZero.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let callFaultSources ← match ZkEvm.WordDsl.CallFault.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let accountReadSources ← match ZkEvm.WordDsl.AccountReads.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let callDepthFailureSources ← match ZkEvm.WordDsl.CallDepthSoftFailure.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let callEmptyCodeSources ← match ZkEvm.WordDsl.CallEmptyCode.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let callEmptyTouchSources ← match ZkEvm.WordDsl.CallEmptyTouch.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let logSources ← match ZkEvm.WordDsl.LogOpcodes.components with
    | .ok sources => pure sources
    | .error message => throw (IO.userError message)
  let sources := ZkEvm.WordDsl.ArithmeticLibrary.components ++
    ZkEvm.WordDsl.Memory.components ++ ZkEvm.WordDsl.Copy.components ++
    ZkEvm.WordDsl.Control.components ++ ZkEvm.WordDsl.Stack.components ++
    getterSources ++ environmentSources ++ declarationSources ++
    ZkEvm.WordDsl.Jump.components ++ ZkEvm.WordDsl.Push.components ++
    completedControlFaultSources ++ ZkEvm.WordDsl.IndexedEnvironment.components ++
    sourceFaultSources ++ ZkEvm.WordDsl.Calldata.components ++
    ZkEvm.WordDsl.MemoryOpcodes.components ++ ZkEvm.WordDsl.CopyResources.components ++
    ZkEvm.WordDsl.StorageReads.components ++ journalSources ++ frameExitSources ++
    copyOpcodeSources ++ ZkEvm.WordDsl.StorageWrites.components ++ frameReturnSources ++
    journalDeclarationSources ++ ZkEvm.WordDsl.PersistentStore.components ++ frameMemoryFaultSources ++
    immutableInputSources ++ kvDeclarationSources ++ ZkEvm.WordDsl.CodeLoading.components ++
    ZkEvm.WordDsl.CodeFinalization.components ++ callEntrySources ++
    ZkEvm.WordDsl.ColdFrameDeclarations.components ++ accountDeclarationSources ++
    ZkEvm.WordDsl.Keccak.components ++ ZkEvm.WordDsl.CallResolutionZero.components ++
    callPreparationSources ++ callFaultSources ++ ZkEvm.WordDsl.CallAccessFault.components ++
    ZkEvm.WordDsl.RootMessage.components ++ accountReadSources ++ callDepthFailureSources ++
    callEmptyCodeSources ++ ZkEvm.WordDsl.ExternalCodeCopy.components ++
    ZkEvm.WordDsl.CallDelegationZero.components ++
    ZkEvm.WordDsl.SpongeBE.components ++ ZkEvm.WordDsl.Sha3.components ++
    callEmptyTouchSources ++ ZkEvm.WordDsl.TransactionHeaderLibrary.components ++ logSources
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-dsl [output.json]")
