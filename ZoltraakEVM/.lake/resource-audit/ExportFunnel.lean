import ZkEvm.Circuit.MemoryOpcodes
open ZkEvm.Circuit Std.Tactic.BVDecide

def reverseByteWindow (first second : BVExpr 256) (offset : BVExpr 5) : BVExpr 256 :=
  let shifted : BVExpr 512 := (List.range 5).reverse.foldl (fun current stage =>
    let other := BVExpr.shiftLeft current (.const (.ofNat 8 (8 * 2 ^ stage)))
    .bin current .xor (.bin (.bin current .xor other) .and
      (.replicate 512 (.extract stage 1 offset) rfl))) (.append first second rfl)
  .extract 256 256 shifted

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let defs ← match (do
    let first : BVExpr 256 := .var 0
    let second : BVExpr 256 := .var 1
    let offset : BVExpr 5 := .extract 0 5 (scalarInput 2)
    let old : NamedCircuit := {
      name := "funnel_low_to_high"
      circuit := ← lower #[256,256,64] (copyWordWindow first second offset) }
    let next : NamedCircuit := {
      name := "funnel_high_to_low"
      circuit := ← lower #[256,256,64] (reverseByteWindow first second offset) }
    pure #[old,next] : Except String (Array NamedCircuit)) with
    | .ok defs => pure defs
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson defs).compress ++ "\n")
