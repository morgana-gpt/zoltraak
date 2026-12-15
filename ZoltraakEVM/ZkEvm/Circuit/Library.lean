import ZkEvm.Circuit.StorageOpcodes
import ZkEvm.Circuit.CopyOpcodes
import ZkEvm.Circuit.FrameExit
import ZkEvm.Circuit.AccountOpcodes
import ZkEvm.Circuit.FrameReturn

/-! Link the concrete finite worker libraries without duplicating their
shared definitions. Named pure calls are resolved by the Rust compiler. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

def concreteComponentLibrary : Except String (Array NamedCircuit) := do
  return (← integerComponents) ++ (← copyOpcodeWorkers) ++ (← storageOpcodeWorkers) ++
    (← frameExitWorkers) ++ (← accountOpcodeWorkers) ++ (← frameReturnWorkers)

end ZkEvm.Circuit
