import ZkEvm.Circuit.WideProduct

/-! Rectangular full products in private native-frame banks. Operand lengths
are independently in 1…32 radix-2²⁵⁶ digits. Flags 129–131 belong to this
family; the existing equal-width product protocol is unchanged. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def wideRectPacked (high countA countB column term finish : BVExpr 6)
    (bankA bankB bankOut : BVExpr 3) : BVExpr 64 :=
  ([(0,zeroExtend high 58),(6,zeroExtend countA 58),(12,zeroExtend countB 58),
    (18,zeroExtend column 58),(24,zeroExtend term 58),(30,zeroExtend finish 58),
    (36,zeroExtend bankA 61),(39,zeroExtend bankB 61),(42,zeroExtend bankOut 61)] :
      List (Nat × BVExpr 64)).foldl
    (fun value part => .bin value .xor (.un (.rotateLeft part.1) part.2)) (.const 0)

def wideRectCursor (clock packed : PortWord) (low middle : Array PortWord) : Array PortWord :=
  #[constantWord 130,inputWord 0,inputWord 1,inputWord 2,clock] ++ low ++ middle ++ #[packed]

/-- Inputs: run, frame, start clock, operand digit counts A/B and bank IDs A/B/output. -/
def wideRectBegin : Except String NamedCircuit := do
  let countA : BVExpr 6 := .extract 0 6 (scalarInput 3)
  let countB : BVExpr 6 := .extract 0 6 (scalarInput 4)
  let bankA : BVExpr 3 := .extract 0 3 (scalarInput 5)
  let bankB : BVExpr 3 := .extract 0 3 (scalarInput 6)
  let bankOut : BVExpr 3 := .extract 0 3 (scalarInput 7)
  let ordinary := [wideRectPacked (.const 0) countA countB (.const 0) (.const 0)
    (.const 0) bankA bankB bankOut,zeroExtend countA 58,zeroExtend countB 58,
    zeroExtend bankA 61,zeroExtend bankB 61,zeroExtend bankOut 61]
  let guards := [borrow (scalarInput 2) (.const 1)] ++
    ([countA,countB].flatMap fun count => [zeroExtend (.un .not (anyBit count)) 63,
      zeroExtend (unsignedLess (.const 32) count) 63]) ++
    ([(bankA,bankB),(bankA,bankOut),(bankB,bankOut)].map fun banks =>
      zeroExtend (.un .not (anyBit (.bin banks.1 .xor banks.2))) 63)
  modexpComponent "wide_rect_begin" 8 ordinary guards
    #[#[constantWord 129] ++ laneInputs 0 3 ++ laneOutputs 1 5]
    #[wideRectCursor (inputWord 2) (outputWord 0)
      (Array.replicate 4 (constantWord 0)) (Array.replicate 4 (constantWord 0))]

/-- Cursor payload 13, two source words at 13–20, their old timestamps at
21–22 and the eight actual native product result hints at 23–30. -/
def wideRectTerm : Except String NamedCircuit := do
  let packed := scalarInput 12
  let high : BVExpr 6 := .extract 0 6 packed
  let countA : BVExpr 6 := .extract 6 6 packed
  let countB : BVExpr 6 := .extract 12 6 packed
  let column : BVExpr 6 := .extract 18 6 packed
  let term : BVExpr 6 := .extract 24 6 packed
  let finish : BVExpr 6 := zeroExtend (.extract 30 5 packed) 1
  let bankA : BVExpr 3 := .extract 36 3 packed
  let bankB : BVExpr 3 := .extract 39 3 packed
  let bankOut : BVExpr 3 := .extract 42 3 packed
  let other := rippleSubtract column term
  let accumulator : BVExpr 518 := .append high
    (.append (keccakSliceInputWord 8) (keccakSliceInputWord 4) rfl) rfl
  let product : BVExpr 512 := .append (keccakSliceInputWord 27) (keccakSliceInputWord 23) rfl
  let sum : BVExpr 519 := (rippleAdd (zeroExtend accumulator 1) (zeroExtend product 7)).1
  let ordinary := [add64 (scalarInput 3) (.const 1),
    wideRectPacked (.extract 512 6 sum) countA countB column (.bin term .add (.const 1)) finish
      bankA bankB bankOut,
    zeroExtend (.append bankA term rfl : BVExpr 9) 55,
    zeroExtend (.append bankB other rfl : BVExpr 9) 55,
    wideRectPacked high countA countB column term finish bankA bankB bankOut] ++
    (List.range 8).map (fun limb => .extract (64*limb) 64 sum)
  let guards := [carry (scalarInput 3),zeroExtend (.extract 518 1 sum) 63,
    zeroExtend (unsignedLess finish term) 63,
    zeroExtend (.un .not (unsignedLess term countA)) 63,
    zeroExtend (.un .not (unsignedLess other countB)) 63,
    timestampGuard (scalarInput 21) (scalarInput 3),
    timestampGuard (scalarInput 22) (scalarInput 3)]
  let source := fun key time value => memory 0 (inputWord 1) key time value
  let a := laneInputs 13 4
  let b := laneInputs 17 4
  modexpComponent "wide_rect_term" 31 ordinary guards
    #[wideRectCursor (inputWord 3) (outputWord 4) (laneInputs 4 4) (laneInputs 8 4),
      source (outputWord 2) (inputWord 21) a,source (outputWord 3) (inputWord 22) b]
    #[wideRectCursor (outputWord 0) (outputWord 1) (laneOutputs 5 4) (laneOutputs 9 4),
      source (outputWord 2) (inputWord 3) a,source (outputWord 3) (inputWord 3) b]
    #[⟨"integer_mul256_wide",a ++ b,laneInputs 23 8⟩]

/-- Finish requires the full remaining carry to be zero at the receive port. -/
def wideRectColumn (last : Bool) : Except String NamedCircuit := do
  let packed := scalarInput 12
  let high : BVExpr 6 := if last then .const 0 else .extract 0 6 packed
  let countA : BVExpr 6 := .extract 6 6 packed
  let countB : BVExpr 6 := .extract 12 6 packed
  let lastColumn := rippleSubtract (.bin countA .add countB) (.const 1)
  let column : BVExpr 6 := if last then lastColumn else .extract 18 6 packed
  let finish : BVExpr 6 := if last then rippleSubtract countA (.const 1)
    else zeroExtend (.extract 30 5 packed) 1
  let term : BVExpr 6 := .bin finish .add (.const 1)
  let bankA : BVExpr 3 := .extract 36 3 packed
  let bankB : BVExpr 3 := .extract 39 3 packed
  let bankOut : BVExpr 3 := .extract 42 3 packed
  let nextColumn : BVExpr 6 := .bin column .add (.const 1)
  let nextTerm := modexpSelect (unsignedLess nextColumn countB) (.const 0)
    (.bin (rippleSubtract nextColumn countB) .add (.const 1))
  let bound := rippleSubtract countA (.const 1)
  let nextEnd := modexpSelect (unsignedLess nextColumn bound) nextColumn bound
  let nextPacked : BVExpr 64 := if last then .const 0 else
    wideRectPacked (.const 0) countA countB nextColumn nextTerm nextEnd bankA bankB bankOut
  let ordinary := [add64 (scalarInput 3) (.const 1),
    wideRectPacked high countA countB column term finish bankA bankB bankOut,nextPacked,
    zeroExtend (.append bankOut column rfl : BVExpr 9) 55,zeroExtend high 58,
    zeroExtend countA 58,zeroExtend countB 58,zeroExtend bankA 61,
    zeroExtend bankB 61,zeroExtend bankOut 61]
  let guards := [carry (scalarInput 3),timestampGuard (scalarInput 17) (scalarInput 3)] ++
    if last then [] else [zeroExtend (.un .not (unsignedLess column lastColumn)) 63]
  let record := fun time value => memory 0 (inputWord 1) (outputWord 3) time value
  modexpComponent (if last then "wide_rect_finish" else "wide_rect_column") 18 ordinary guards
    #[wideRectCursor (inputWord 3) (outputWord 1) (laneInputs 4 4)
      (if last then Array.replicate 4 (constantWord 0) else laneInputs 8 4),
      record (inputWord 17) (laneInputs 13 4)]
    #[record (inputWord 3) (laneInputs 4 4),
      if last then #[constantWord 131,inputWord 0,inputWord 1,inputWord 2] ++ laneOutputs 5 5 ++ #[outputWord 0]
      else wideRectCursor (outputWord 0) (outputWord 2) (laneInputs 8 4)
        #[outputWord 4,constantWord 0,constantWord 0,constantWord 0]]

def wideRectProductComponents : Except String (Array NamedCircuit) := do
  return #[← wideRectBegin,← wideRectTerm,← wideRectColumn false,← wideRectColumn true]

end ZkEvm.Circuit
