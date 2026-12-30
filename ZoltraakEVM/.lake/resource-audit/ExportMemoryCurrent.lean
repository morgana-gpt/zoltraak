import ZkEvm.Circuit.Memory
open ZkEvm.Circuit Std.Tactic.BVDecide

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let defs ← match (do
    let square : NamedCircuit := {
      name := "memory_square_remainder"
      circuit := ← lower #[64] (zeroExtend (memorySquareRemainder (.extract 0 9 (scalarInput 0))) 55) }
    pure #[← memoryGrow,← memoryGrowOne,← memoryQuote,square]
      : Except String (Array NamedCircuit)) with
    | .ok defs => pure defs
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson defs).compress ++ "\n")
