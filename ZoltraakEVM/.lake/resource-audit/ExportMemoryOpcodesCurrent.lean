import ZkEvm.Circuit.MemoryOpcodes
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let defs ← match (do
    let mut result := #[← memoryGrow,← memoryGrowOne]
    for opcode in [MemoryOpcode.load, .store] do
      for unaligned in [false,true] do
        for growth in [MemoryGrowth.within,.one,.general] do
          result := result.push (← memoryOpcode opcode unaligned growth)
    for growth in [MemoryGrowth.within,.one,.general] do
      result := result.push (← memoryOpcode .storeByte false growth)
    pure result : Except String (Array NamedCircuit)) with
    | .ok defs => pure defs
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson defs).compress ++ "\n")
