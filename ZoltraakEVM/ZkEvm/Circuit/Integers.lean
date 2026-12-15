import ZkEvm.Circuit.Calldata

/-! Integer multiplication uses shared bounded Rust DSL circuits rather than
the backend's carryless field products. The four expected result limbs are
bound to their pure callee by an ordinary call receipt. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def integerComponents : Except String (Array NamedCircuit) := do
  let mut result ← calldataComponents
  result := result.push (← binaryStep 0x02 (.var 16) (cost := 5)
    (additionalWidths := #[256])
    (calls := #[{
      callee := "integer_mul256_low"
      arguments := laneInputs 12 8
      results := laneInputs 25 4 }]))
  let small ← binaryStep 0x02 (.var 16) (variant := 2) (cost := 5)
    (additionalWidths := #[256])
    (calls := #[{
      callee := "integer_mul64_wide"
      arguments := #[inputWord 12, inputWord 16]
      results := laneInputs 25 2 }])
  result := result.push { small with
    zeroInputs := small.zeroInputs ++ (Array.range 192).map (· + 64 * 13) ++
      (Array.range 192).map (· + 64 * 17) ++
      (Array.range 128).map (· + 64 * 27) }
  result := result.push (← arithmeticPessimistic 0x02 (some (.var 15)) (some 5) #[256]
    #[{
      callee := "integer_mul256_low"
      arguments := laneInputs 12 8
      results := laneInputs 24 4 }])
  return result

end ZkEvm.Circuit
