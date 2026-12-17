import ZkEvm.Circuit.ModexpPrecompile

/-! Ranked Comba full products in eight 64-word banks of a native frame's
private RAM. A request uses 1…32 radix 2^256 digits. Squaring coalesces diagonal
reads and doubles offdiagonal products. Flags 123–125 belong to this family. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Low 6 bits carry the high accumulator bits. Next 33 bits carry
n/column/term/end 6 bits each and three bank IDs 3 bits each. All remaining bits are zero. -/
def wideProductPacked (high n column term finish : BVExpr 6) (bankA bankB bankOut : BVExpr 3) : BVExpr 64 :=
  ([(0,zeroExtend high 58),(6,zeroExtend n 58),(12,zeroExtend column 58),
    (18,zeroExtend term 58),(24,zeroExtend finish 58),(30,zeroExtend bankA 61),
    (33,zeroExtend bankB 61),(36,zeroExtend bankOut 61)] : List (Nat × BVExpr 64)).foldl
      (fun value part => .bin value .xor (.un (.rotateLeft part.1) part.2)) (.const 0)

def wideProductCursor (clock packed : PortWord) (low middle : Array PortWord) : Array PortWord :=
  #[constantWord 124,inputWord 0,inputWord 1,inputWord 2,clock] ++ low ++ middle ++ #[packed]

def wideProductBegin : Except String NamedCircuit := do
  let n : BVExpr 6 := .extract 0 6 (scalarInput 3)
  let bankA : BVExpr 3 := .extract 0 3 (scalarInput 4)
  let bankB : BVExpr 3 := .extract 0 3 (scalarInput 5)
  let bankOut : BVExpr 3 := .extract 0 3 (scalarInput 6)
  let ordinary := [wideProductPacked (.const 0) n (.const 0) (.const 0) (.const 0) bankA bankB bankOut,
    zeroExtend n 58,zeroExtend bankA 61,zeroExtend bankB 61,zeroExtend bankOut 61]
  let guards := [borrow (scalarInput 2) (.const 1),zeroExtend (.un .not (anyBit n)) 63,
    zeroExtend (unsignedLess (.const 32) n) 63,
    zeroExtend (.un .not (anyBit (.bin bankOut .xor bankA))) 63,
    zeroExtend (.un .not (anyBit (.bin bankOut .xor bankB))) 63]
  modexpComponent "wide_product_begin" 7 ordinary guards
    #[#[constantWord 123] ++ laneInputs 0 3 ++ laneOutputs 1 4]
    #[wideProductCursor (inputWord 2) (outputWord 0)
      (Array.replicate 4 (constantWord 0)) (Array.replicate 4 (constantWord 0))]

inductive WideProductTerm where
  | distinct | squareOffDiagonal | squareDiagonal
  deriving BEq

/-- Thirteen cursor payload words followed by two four-word source digits,
timestamps at indices 21/22 and eight actual native result hints at 23…30. Diagonal inputs for sourceB are unused. -/
def wideProductTerm (kind : WideProductTerm) : Except String NamedCircuit := do
  let packed := scalarInput 12
  let high : BVExpr 6 := .extract 0 6 packed
  let n : BVExpr 6 := .extract 6 6 packed
  let term : BVExpr 6 := .extract 18 6 packed
  let finish : BVExpr 6 := zeroExtend (.extract 24 5 packed) 1
  let bankA : BVExpr 3 := .extract 30 3 packed
  let bankB : BVExpr 3 := if kind == .distinct then .extract 33 3 packed else bankA
  let bankOut : BVExpr 3 := .extract 36 3 packed
  let column : BVExpr 6 := if kind == .squareDiagonal then .shiftLeft term (.const (1 : BitVec 8))
    else .extract 12 6 packed
  let other := rippleSubtract column term
  let oldPacked := wideProductPacked high n column term finish bankA bankB bankOut
  let keyA := zeroExtend (.append bankA term rfl : BVExpr 9) 55
  let keyB := if kind == .squareDiagonal then keyA else zeroExtend (.append bankB other rfl : BVExpr 9) 55
  let accumulator : BVExpr 518 := .append high
    (.append (keccakSliceInputWord 8) (keccakSliceInputWord 4) rfl) rfl
  let product : BVExpr 512 := .append (keccakSliceInputWord 27) (keccakSliceInputWord 23) rfl
  let increment : BVExpr 518 := if kind == .squareOffDiagonal then
    zeroExtend (.append product (.const (0 : BitVec 1)) rfl) 5 else zeroExtend product 6
  let sum : BVExpr 519 := (rippleAdd (zeroExtend accumulator 1) (zeroExtend increment 1)).1
  let nextPacked := wideProductPacked (.extract 512 6 sum) n column
    (.bin term .add (.const 1)) finish bankA bankB bankOut
  let ordinary := [add64 (scalarInput 3) (.const 1),nextPacked,keyA,keyB,oldPacked] ++
    (List.range 8).map (fun limb => .extract (64*limb) 64 sum)
  let guards := [carry (scalarInput 3),zeroExtend (.extract 518 1 sum) 63,
    zeroExtend (unsignedLess finish term) 63,
    timestampGuard (scalarInput 21) (scalarInput 3)] ++
    (if kind == .distinct then [zeroExtend (.un .not (anyBit (.bin bankA .xor bankB))) 63]
      else if kind == .squareOffDiagonal then
        [zeroExtend (.un .not (unsignedLess term other)) 63] else []) ++
    (if kind == .squareDiagonal then [] else [timestampGuard (scalarInput 22) (scalarInput 3)])
  let a := laneInputs 13 4
  let b := if kind == .squareDiagonal then a else laneInputs 17 4
  let source := fun key time value => memory 0 (inputWord 1) key time value
  let mut receives := #[wideProductCursor (inputWord 3) (outputWord 4)
    (laneInputs 4 4) (laneInputs 8 4),source (outputWord 2) (inputWord 21) a]
  let mut sends := #[wideProductCursor (outputWord 0) (outputWord 1)
    (laneOutputs 5 4) (laneOutputs 9 4),source (outputWord 2) (inputWord 3) a]
  if kind != .squareDiagonal then
    receives := receives.push (source (outputWord 3) (inputWord 22) b)
    sends := sends.push (source (outputWord 3) (inputWord 3) b)
  modexpComponent (match kind with
    | .distinct => "wide_product_term"
    | .squareOffDiagonal => "wide_product_square_off_diagonal"
    | .squareDiagonal => "wide_product_square_diagonal") 31 ordinary guards receives sends
    #[⟨"integer_mul256_wide",a ++ b,laneInputs 23 8⟩]

/-- Thirteen cursor payload words, previous output digit at 13…16 and timestamp at 17. Column
completion reconstructs term=end+1 at the receive port, preventing early exit.
The final case receives zero upper carry structurally and never emits flag 124. -/
def wideProductColumn (last : Bool) : Except String NamedCircuit := do
  let packed := scalarInput 12
  let high : BVExpr 6 := if last then .const 0 else .extract 0 6 packed
  let n : BVExpr 6 := .extract 6 6 packed
  let lastColumn := rippleSubtract (.shiftLeft n (.const (1 : BitVec 8))) (.const 1)
  let column : BVExpr 6 := if last then lastColumn else .extract 12 6 packed
  let finish : BVExpr 6 := if last then rippleSubtract n (.const 1)
    else zeroExtend (.extract 24 5 packed) 1
  let term : BVExpr 6 := .bin finish .add (.const 1)
  let bankA : BVExpr 3 := .extract 30 3 packed
  let bankB : BVExpr 3 := .extract 33 3 packed
  let bankOut : BVExpr 3 := .extract 36 3 packed
  let oldPacked := wideProductPacked high n column term finish bankA bankB bankOut
  let nextColumn : BVExpr 6 := .bin column .add (.const 1)
  let nextTerm := modexpSelect (unsignedLess nextColumn n) (.const 0)
    (.bin (rippleSubtract nextColumn n) .add (.const 1))
  let square : BVExpr 1 := .un .not (anyBit (.bin bankA .xor bankB))
  let candidateEnd := modexpSelect square (.shiftRight nextColumn (.const (1 : BitVec 8))) nextColumn
  let bound := rippleSubtract n (.const 1)
  let nextEnd := modexpSelect (unsignedLess candidateEnd bound) candidateEnd bound
  let nextPacked := if last then (.const 0 : BVExpr 64) else
    wideProductPacked (.const 0) n nextColumn nextTerm nextEnd bankA bankB bankOut
  let ordinary := [add64 (scalarInput 3) (.const 1),oldPacked,nextPacked,
    zeroExtend (.append bankOut column rfl : BVExpr 9) 55,zeroExtend high 58,
    zeroExtend n 58,zeroExtend bankA 61,zeroExtend bankB 61,zeroExtend bankOut 61]
  let guards := [carry (scalarInput 3),timestampGuard (scalarInput 17) (scalarInput 3)] ++
    (if last then [] else [zeroExtend (.un .not (unsignedLess column lastColumn)) 63])
  let oldMiddle := if last then Array.replicate 4 (constantWord 0) else laneInputs 8 4
  let record := fun time value => memory 0 (inputWord 1) (outputWord 3) time value
  modexpComponent (if last then "wide_product_finish" else "wide_product_column") 18 ordinary guards
    #[wideProductCursor (inputWord 3) (outputWord 1) (laneInputs 4 4) oldMiddle,
      record (inputWord 17) (laneInputs 13 4)]
    #[record (inputWord 3) (laneInputs 4 4),
      if last then #[constantWord 125,inputWord 0,inputWord 1,inputWord 2] ++ laneOutputs 5 4 ++ #[outputWord 0]
      else wideProductCursor (outputWord 0) (outputWord 2) (laneInputs 8 4)
        #[outputWord 4,constantWord 0,constantWord 0,constantWord 0]]

def wideProductComponents : Except String (Array NamedCircuit) := do
  return #[← wideProductBegin,← wideProductTerm .distinct,
    ← wideProductTerm .squareOffDiagonal,← wideProductTerm .squareDiagonal,
    ← wideProductColumn false,← wideProductColumn true]

end ZkEvm.Circuit
