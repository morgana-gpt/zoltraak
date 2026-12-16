import ZkEvm.Circuit.ModularOpcodes
open ZkEvm.Circuit

def main : IO Unit := do
  let .ok components := modularOpcodeWorkers | throw (IO.userError "modular opcode lowering failed")
  IO.println ((Lean.toJson components).compress)
