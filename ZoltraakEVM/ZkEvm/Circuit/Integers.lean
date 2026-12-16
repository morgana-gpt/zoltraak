import ZkEvm.Circuit.Calldata

/-! Integer multiplication uses shared bounded Rust DSL circuits rather than
the backend's carryless field products. The four expected result limbs are
bound to their pure callee by an ordinary call receipt. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def multiplicationOpcodeComponents : Except String (Array NamedCircuit) := do
  let mut result : Array NamedCircuit := #[]
  result := result.push (← binaryStep 0x02 (.var 16) (cost := 5)
    (additionalWidths := #[256])
    (calls := #[{
      callee := "integer_mul256_low"
      arguments := laneInputs 12 8
      results := laneInputs 25 4 }]))
  let small ← binaryStep 0x02 (zeroExtend (.extract 0 128 (.var 16 : BVExpr 256)) 128)
    (variant := 2) (cost := 5)
    (additionalWidths := #[256])
    (calls := #[{
      callee := "integer_mul64_wide"
      arguments := #[inputWord 12, inputWord 16]
      results := laneInputs 25 2 }])
  -- Canonical resource words enforce the64-bit operand domain. The fixed
  --2→2 helper receipt binds the complete128-bit result; higher private limbs
  --are unused rather than constrained by512 redundant pin rows.
  let top := #[inputWord 12,constantWord 0,constantWord 0,constantWord 0]
  let lower := #[inputWord 16,constantWord 0,constantWord 0,constantWord 0]
  result := result.push { small with
    receives := (small.receives.set! 1
      (memory 3 (inputWord 1) (outputWord 8) (inputWord 20) top)).set! 2
      (memory 3 (inputWord 1) (outputWord 9) (inputWord 21) lower)
    sends := small.sends.set! 1
      (memory 3 (inputWord 1) (outputWord 8) (inputWord 3) top) }
  result := result.push (← arithmeticPessimistic 0x02 (some (.var 15)) (some 5) #[256]
    #[{
      callee := "integer_mul256_low"
      arguments := laneInputs 12 8
      results := laneInputs 24 4 }])
  return result

/-- Full library prefix plus the independently exportable three MUL bodies. -/
def integerComponents : Except String (Array NamedCircuit) := do
  return (← calldataComponents) ++ (← multiplicationOpcodeComponents)

end ZkEvm.Circuit
