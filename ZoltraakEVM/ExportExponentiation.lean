import ZkEvm.Circuit.Exponentiation
open ZkEvm.Circuit

def main : IO Unit := do
  let .ok components := exponentiationWorkers | throw (IO.userError "EXP lowering failed")
  IO.println ((Lean.toJson components).compress)
