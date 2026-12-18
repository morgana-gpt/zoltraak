import ZkEvm.WordDsl

/-! The shared Keccak-f[1600] callable, with 25 input and 25 output lanes.
Its single specialized instruction is not expanded into Boolean constraints.
The compiler supplies the 25 midpoint lanes used by the two-half protocol.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Keccak

private def inputName (lane : Nat) : String := s!"input_lane_{lane}"
private def outputName (lane : Nat) : String := s!"output_lane_{lane}"

def permutation : Source := Id.run do
  let lanes := Array.range 25
  let inputExpressions := lanes.map (fun lane => Expr.word (inputName lane))
  let outputExpressions := lanes.map (fun lane => Expr.word (outputName lane))
  return {
    name := "keccak_f1600"
    inputs := lanes.map (fun lane =>
      ⟨inputName lane, s!"Input Keccak lane {lane}; 64 little-endian bits"⟩)
    instructions := #[{
      results := lanes.map (fun lane =>
        ⟨outputName lane, s!"Output Keccak lane {lane}, after all 24 rounds"⟩)
      operation := .keccakF inputExpressions }]
    assertions := #[]
    outputs := lanes.map (fun lane =>
      ⟨outputName lane, s!"Output Keccak lane {lane}", Expr.word (outputName lane)⟩)
    sends := #[], receives := #[]
    callable := some ⟨"keccak_f1600", inputExpressions⟩
    returns := outputExpressions }

def components : Array Source := #[permutation]

end ZkEvm.WordDsl.Keccak
