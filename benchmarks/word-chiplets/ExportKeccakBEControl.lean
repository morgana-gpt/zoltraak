import ZkEvm.WordDsl

/-! Control-only source for the explicit BE operation. This is not a new
production callable: the eventual SHA3 caller inlines the same operation.
-/
set_option autoImplicit false
open ZkEvm.WordDsl

private def probe : Source := Id.run do
  let lanes := Array.range 25
  let inputName := fun (lane : Nat) => s!"input_lane_{lane}"
  let outputName := fun (lane : Nat) => s!"output_lane_{lane}"
  let input := lanes.map (fun lane => Expr.word (inputName lane))
  let output := lanes.map (fun lane => Expr.word (outputName lane))
  return {
    name := "keccak_f1600_be_control"
    inputs := lanes.map (fun lane =>
      ⟨inputName lane, s!"BE input word for Keccak lane {lane}"⟩)
    instructions := #[{
      results := lanes.map (fun lane =>
        ⟨outputName lane, s!"BE output word for Keccak lane {lane}"⟩)
      operation := .keccakFBE input }]
    assertions := #[]
    outputs := lanes.map (fun lane =>
      ⟨outputName lane, s!"BE output word for Keccak lane {lane}",
        Expr.word (outputName lane)⟩)
    sends := #[], receives := #[]
    callable := some ⟨"keccak_f1600_be_control", input⟩
    returns := output }

def main : IO Unit := IO.println (Lean.toJson #[probe]).compress
