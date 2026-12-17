import ZkEvm.Circuit.StorageOpcodes
import ZkEvm.Circuit.AccountOpcodes
import ZkEvm.Circuit.SelfDestruct
import ZkEvm.Circuit.LogOpcodes
import ZkEvm.Circuit.CallResolution
import ZkEvm.Circuit.CallEntry
import ZkEvm.Circuit.CreationPrecheck
import ZkEvm.Circuit.CreationEntry
import ZkEvm.Circuit.CreationReturn
import ZkEvm.Circuit.RootCreationReturn
import ZkEvm.Circuit.RootCreationEntry
import ZkEvm.Circuit.RootSettlement

open ZkEvm.Circuit

/-- Select all head endpoints/observers and the cleared rollback component.
The frozen catalogue overlay separately checks complete producer coverage. -/
def journalFrontierComponents : Except String (Array NamedCircuit) := do
  let candidates := #[← revertWord] ++ (← storageOpcodeWorkers) ++
    (← accountOpcodeWorkers) ++ (← selfDestructWorkers) ++ (← logOpcodeWorkers) ++
    (← callResolutionWorkers) ++ (← callEntryWorkers) ++ (← creationPrecheckWorkers) ++
    (← creationEntryWorkers) ++ (← creationReturnWorkers) ++ (← rootCreationReturnWorkers) ++
    (← frameReturnWorkers) ++ (← rootAdmissionWorkers) ++ (← rootCallEffectsWorkers) ++
    (← rootCreationEntryWorkers) ++ (← rootSettlementWorkers)
  let isHead := fun (port : Array PortWord) => match port[0]? with
    | some (.constant 21) => true
    | _ => false
  let components := candidates.filter fun component => component.name == "revert_word" ||
    component.receives.any isHead || component.sends.any isHead
  unless components.size == 54 do
    throw s!"expected 54 journal/frontier definitions, got {components.size}"
  return components

def main (arguments : List String) : IO Unit := do
  let [path] := arguments | throw (IO.userError "expected focused output path")
  let components ← match journalFrontierComponents with
    | .ok components => pure components
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson components).compress ++ "\n")
