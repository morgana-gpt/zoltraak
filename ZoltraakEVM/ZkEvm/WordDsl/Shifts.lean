import ZkEvm.WordDsl.StackStep

/-! Direct SHL, SHR and SAR sources. A public whole-word offset q in 0..3
leaves a residual amount r in 0..63. Each such body shares one mask across
all remaining limbs and uses field-affine powers, never committed powers.
A fifth body handles amounts at least 256. SAR uses the canonical sign bit
as an affine zero/all-ones boundary fill.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Shifts
open StackStep

inductive Kind where
  | left | right | arithmeticRight

private def Kind.opcode : Kind → Nat
  | .left => 0x1b | .right => 0x1c | .arithmeticRight => 0x1d
private def Kind.label : Kind → String
  | .left => "SHL_0x1B" | .right => "SHR_0x1C" | .arithmeticRight => "SAR_0x1D"
private def Kind.direction : Kind → Direction
  | .left => .left | _ => .right
private def Kind.isLeft : Kind → Bool
  | .left => true | _ => false
private def Kind.isSigned : Kind → Bool
  | .arithmeticRight => true | _ => false

private def signInstructions (kind : Kind) : Array Instruction :=
  if kind.isSigned then #[instruction "shift_sign" "Canonical sign bit of the EVM operand"
    (.slice (word "stack_lower_3") 63 1)] else #[]

private def fill (kind : Kind) : Expr :=
  if kind.isSigned then (word "shift_sign").scale (2 ^ 64 - 1) else literal 0

private def boundedBody (kind : Kind) (offset : Fin 4) : Body := Id.run do
  let q := offset.val
  let active := 4 - q
  let values := (Array.range active).map fun i =>
    word s!"stack_lower_{if kind.isLeft then i else i + q}"
  let shifted := (Array.range active).map fun i =>
    named s!"shift_result_{i}" s!"Shifted output limb {i} within the active word window"
  let retained := (Array.range active).map fun i =>
    named s!"shift_retained_{i}" s!"Input limb {i} restricted by the shared mask"
  let results := shifted ++ #[named "shift_mask" "One mask shared by every active limb"] ++ retained ++
    (if kind.isSigned then #[named "shift_fill_part" "Masked sign fill at the upper boundary"] else #[])
  let resultAt := fun position =>
    if kind.isLeft then
      if position < q then literal 0 else word s!"shift_result_{position - q}"
    else if position < active then word s!"shift_result_{position}" else fill kind
  return {
    instructions := #[instruction "shift_amount" "Residual shift amount below 64"
      (.slice (word "stack_top_0") 0 6)] ++ signInstructions kind ++
      #[⟨results, .shiftChain64 values (word "shift_amount") kind.direction
        (if kind.isSigned then some (fill kind) else none)⟩]
    assertions := #[
      .equal (word "stack_top_0") ((literal (q * 64)).xor (word "shift_amount")),
      .equal (word "stack_top_1") (literal 0), .equal (word "stack_top_2") (literal 0),
      .equal (word "stack_top_3") (literal 0)]
    result := ⟨resultAt 0, resultAt 1, resultAt 2, resultAt 3⟩ }

def bounded (kind : Kind) (offset : Fin 4) : Source :=
  binary s!"opcode_{kind.label}_words_{offset.val}" (literal kind.opcode) (literal 3)
    (boundedBody kind offset)

def outOfRange (kind : Kind) : Source :=
  binary s!"opcode_{kind.label}_out_of_range" (literal kind.opcode) (literal 3) {
    instructions := signInstructions kind ++ #[instruction "shift_below_256"
      "Canonical flag identifying the bounded shift bodies"
      (.lessThan (Word256.ofPrefix "stack_top").toArray #[literal 256, literal 0, literal 0, literal 0])]
    assertions := #[.equal (word "shift_below_256") (literal 0)]
    result := ⟨fill kind, fill kind, fill kind, fill kind⟩ }

def components : Array Source := Id.run do
  let mut sources := #[]
  for kind in #[Kind.left, Kind.right, Kind.arithmeticRight] do
    for offset in (#[(0 : Fin 4), 1, 2, 3]) do
      sources := sources.push (bounded kind offset)
    sources := sources.push (outOfRange kind)
  return sources

end ZkEvm.WordDsl.Shifts
