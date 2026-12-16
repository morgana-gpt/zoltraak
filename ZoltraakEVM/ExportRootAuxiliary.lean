import ZkEvm.Circuit.RootInputHistory
open ZkEvm.Circuit

def main : IO Unit := do
  let .ok state := rootTransientWarmthWorkers | throw (IO.userError "transient/warmth lowering failed")
  let .ok literals := rootInputHistoryWorkers | throw (IO.userError "input/history lowering failed")
  IO.println ((Lean.toJson (state ++ literals)).compress)
