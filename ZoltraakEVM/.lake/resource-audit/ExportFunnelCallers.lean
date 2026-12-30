import ZkEvm.Circuit.Fault
import ZkEvm.Circuit.Blake2Precompile
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let defs ← match (do
    let mut result := #[← memoryGrow,← memoryGrowOne,← memoryQuote,← copyTail]
    for kind in [CopyFragmentKind.zero,.separate,.first,.second] do
      result := result.push (← copyFragment kind)
    for growth in [MemoryGrowth.within,.one,.general] do
      result := result.push (← memoryOpcode .load true growth)
    result := result.push (← memoryPessimistic .load)
    result := result.push (← keccakSliceFinal .unaligned)
    result := result.push (← blake2PrecompilePessimistic)
    pure result : Except String (Array NamedCircuit)) with
    | .ok defs => pure defs
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson defs).compress ++ "\n")
