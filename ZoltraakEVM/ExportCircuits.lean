import ZkEvm.Circuit.Library
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let (path, selection) ← match args with
    | [path] => pure (path,concreteComponentLibrary)
    | [path,"copy-slices"] => pure (path,copySliceWorkers)
    | [path,"selfdestruct"] => pure (path,selfDestructWorkers)
    | [path,"logs"] => pure (path,logOpcodeWorkers)
    | [path,"call-entry"] => pure (path,callEntryWorkers)
    | [path,"call-cold"] => pure (path,callColdDeclarationWorkers)
    | [path,"call-prepare"] => pure (path,callPrepareWorkers)
    | [path,"call-resolution"] => pure (path,callResolutionWorkers)
    | [path,"frame-return"] => pure (path,frameReturnWorkers)
    | [path,"accounts"] => pure (path,accountOpcodeWorkers)
    | [path,"frame-exits"] => pure (path,frameExitWorkers)
    | [path,"storage"] => pure (path,storageOpcodeWorkers)
    | [path,"copy-opcodes"] => pure (path,copyOpcodeWorkers)
    | [path,"copy"] => pure (path, do
        return (← copyResourceComponents) ++ (← copySliceWorkers))
    | _ => throw (IO.userError "expected output path, optionally followed by copy, copy-slices, copy-opcodes, frame-exits, frame-return, accounts, storage, logs, selfdestruct, call-prepare, call-resolution, call-entry or call-cold")
  let circuits ← match selection with
    | .ok circuits => pure circuits
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson circuits).compress ++ "\n")
