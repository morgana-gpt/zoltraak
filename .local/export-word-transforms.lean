import ZkEvm.WordDsl
open ZkEvm.WordDsl
private def word := Expr.word
private def named (name role : String) : NamedWord := ⟨name,role⟩
def shiftSource (name : String) (direction : Direction) : Source := {
  name
  inputs := #[named "value" "Input word",named "amount" "Shift amount, below 64"]
  instructions := #[Instruction.shift64 (named "shifted" "Shifted result")
    (named "mask" "Committed mask auxiliary") (named "conjunction" "Committed masked-input auxiliary")
    (word "value") (word "amount") direction]
  assertions := #[]
  outputs := #[⟨"result","Shifted result",word "shifted"⟩]
  sends := #[], receives := #[] }
def maskSource (name : String) (kind : MaskKind) : Source := {
  name
  inputs := #[named "amount" "Mask amount, below 64"]
  instructions := #[⟨#[named "mask" "Mask result"], .mask64 (word "amount") kind⟩]
  assertions := #[]
  outputs := #[⟨"result","Mask result",word "mask"⟩]
  sends := #[], receives := #[] }
def main : IO Unit := do
  let sources := #[shiftSource "shift_left" .left, shiftSource "shift_right" .right,
    maskSource "mask_low" .lowPrefix, maskSource "mask_retained" .leftRetained]
  IO.FS.writeFile ".local/word-dsl-transform-sources.json" ((Lean.toJson sources).compress ++ "\n")
