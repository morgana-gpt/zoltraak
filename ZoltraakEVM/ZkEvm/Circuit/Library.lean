import ZkEvm.Circuit.StorageOpcodes
import ZkEvm.Circuit.CopyOpcodes
import ZkEvm.Circuit.FrameExit
import ZkEvm.Circuit.AccountOpcodes
import ZkEvm.Circuit.FrameReturn
import ZkEvm.Circuit.LogOpcodes
import ZkEvm.Circuit.SelfDestruct
import ZkEvm.Circuit.CallOpcodes
import ZkEvm.Circuit.CallResolution
import ZkEvm.Circuit.CallEntry

/-! Link the concrete finite worker libraries without duplicating their
shared definitions. Named pure calls are resolved by the Rust compiler. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

def concreteComponentLibrary : Except String (Array NamedCircuit) := do
  return (← integerComponents) ++ (← copyOpcodeWorkers) ++ (← storageOpcodeWorkers) ++
    (← frameExitWorkers) ++ (← accountOpcodeWorkers) ++ (← frameReturnWorkers) ++
    (← logOpcodeWorkers) ++ (← selfDestructWorkers) ++ (← callPrepareWorkers) ++ (← callResolutionWorkers) ++
    (← callEntryWorkers) ++ (← callColdDeclarationWorkers)

end ZkEvm.Circuit
