import ZkEvm.Circuit.WideProduct

/-! Exact quotient/remainder certification for private native-frame banks.
Begin consumes one genuine, fully qualified product completion. The scan binds
all numerator digits, retains the full addition carry, and enforces R < M.
Flags 126–128 belong to this family. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def wideRemainderPacked (additionCarry comparisonCarry : BVExpr 1)
    (digitCount digitIndex : BVExpr 6)
    (numeratorBank quotientBank modulusBank remainderBank productBank : BVExpr 3) : BVExpr 64 :=
  ([(0,zeroExtend additionCarry 63),(1,zeroExtend comparisonCarry 63),
    (2,zeroExtend digitCount 58),(8,zeroExtend digitIndex 58),
    (14,zeroExtend numeratorBank 61),(17,zeroExtend quotientBank 61),
    (20,zeroExtend modulusBank 61),(23,zeroExtend remainderBank 61),
    (26,zeroExtend productBank 61)] : List (Nat × BVExpr 64)).foldl
      (fun value part => .bin value .xor (.un (.rotateLeft part.1) part.2)) (.const 0)

def wideRemainderCursor (clock packed : PortWord) : Array PortWord :=
  #[constantWord 127,inputWord 0,inputWord 1,inputWord 2,clock,packed]

/-- Inputs 0–8 are request payload: run, frame, product start, digit count,
numerator/quotient/modulus/remainder/product bank IDs. Input 9 is the actual
end clock from the independently consumed product completion. -/
def wideRemainderBegin : Except String NamedCircuit := do
  let digitCount : BVExpr 6 := .extract 0 6 (scalarInput 3)
  let numeratorBank : BVExpr 3 := .extract 0 3 (scalarInput 4)
  let quotientBank : BVExpr 3 := .extract 0 3 (scalarInput 5)
  let modulusBank : BVExpr 3 := .extract 0 3 (scalarInput 6)
  let remainderBank : BVExpr 3 := .extract 0 3 (scalarInput 7)
  let productBank : BVExpr 3 := .extract 0 3 (scalarInput 8)
  let ordinary := [wideRemainderPacked (.const 0) (.const 1) digitCount (.const 0)
    numeratorBank quotientBank modulusBank remainderBank productBank,
    zeroExtend digitCount 58,zeroExtend numeratorBank 61,zeroExtend quotientBank 61,
    zeroExtend modulusBank 61,zeroExtend remainderBank 61,zeroExtend productBank 61]
  let distinct := [(numeratorBank,modulusBank),(numeratorBank,remainderBank),
    (numeratorBank,productBank),(modulusBank,remainderBank),
    (modulusBank,productBank),(remainderBank,productBank)]
  let guards := [zeroExtend (.un .not (anyBit digitCount)) 63,
    zeroExtend (unsignedLess (.const 32) digitCount) 63] ++
    distinct.map (fun banks => zeroExtend (.un .not (anyBit (.bin banks.1 .xor banks.2))) 63)
  modexpComponent "wide_remainder_begin" 10 ordinary guards
    #[#[constantWord 126] ++ laneInputs 0 3 ++ laneOutputs 1 6,
      #[constantWord 125,inputWord 0,inputWord 1,inputWord 2,outputWord 1,
        outputWord 3,outputWord 4,outputWord 6,inputWord 9]]
    #[wideRemainderCursor (inputWord 9) (outputWord 0)]

/-- Lower inputs 21: cursor payload 5; product 4; remainder 4; modulus 4;
timestamps for numerator/product/remainder/modulus at 17–20. Upper inputs 11:
cursor payload 5, product 4, and numerator/product timestamps at 9–10.
The numerator value is computed at its memory ports, eliminating equality pins. -/
def wideRemainderStep (lower increment last : Bool) : Except String NamedCircuit := do
  let packed := scalarInput 4
  let additionCarry : BVExpr 1 := if lower then .extract 0 1 packed
    else .const (if increment then 1 else 0)
  let comparisonCarry : BVExpr 1 := if lower then .extract 1 1 packed else .const 0
  let digitCount : BVExpr 6 := .extract 2 6 packed
  let lastIndex := rippleSubtract (.shiftLeft digitCount (.const (1 : BitVec 8))) (.const 1)
  let digitIndex : BVExpr 6 := if last then lastIndex else .extract 8 6 packed
  let numeratorBank : BVExpr 3 := .extract 14 3 packed
  let quotientBank : BVExpr 3 := .extract 17 3 packed
  let modulusBank : BVExpr 3 := .extract 20 3 packed
  let remainderBank : BVExpr 3 := .extract 23 3 packed
  let productBank : BVExpr 3 := .extract 26 3 packed
  let product := keccakSliceInputWord 5
  let remainder : BVExpr 256 := if lower then keccakSliceInputWord 9 else .const 0
  let modulus : BVExpr 256 := if lower then keccakSliceInputWord 13 else .const 0
  let addition : BVExpr 256 × BVExpr 1 := if lower then rippleAdd product remainder additionCarry
    else if increment then rippleAdd product (.const 0) (.const 1) else (product,.const 0)
  let nextComparison : BVExpr 1 := if lower then (rippleAdd remainder (.un .not modulus) comparisonCarry).2
    else .const 0
  let oldPacked := wideRemainderPacked additionCarry comparisonCarry digitCount digitIndex
    numeratorBank quotientBank modulusBank remainderBank productBank
  let nextPacked : BVExpr 64 := if last then .const 0 else
    wideRemainderPacked addition.2 nextComparison digitCount (.bin digitIndex .add (.const 1))
      numeratorBank quotientBank modulusBank remainderBank productBank
  let key := fun bank => zeroExtend (.append bank digitIndex rfl : BVExpr 9) 55
  let ordinary := [add64 (scalarInput 3) (.const 1),oldPacked,nextPacked,
    key numeratorBank,key productBank,key remainderBank,key modulusBank] ++
    wordLimbs addition.1 ++ [zeroExtend digitCount 58,zeroExtend numeratorBank 61,
      zeroExtend quotientBank 61,zeroExtend modulusBank 61,zeroExtend remainderBank 61,zeroExtend productBank 61]
  let guards := [carry (scalarInput 3),
    timestampGuard (scalarInput (if lower then 17 else 9)) (scalarInput 3),
    timestampGuard (scalarInput (if lower then 18 else 10)) (scalarInput 3)] ++
    (if lower then [zeroExtend (.un .not (unsignedLess digitIndex digitCount)) 63,
      timestampGuard (scalarInput 19) (scalarInput 3),timestampGuard (scalarInput 20) (scalarInput 3)]
    else [zeroExtend (unsignedLess digitIndex digitCount) 63] ++
      if last then [zeroExtend addition.2 63]
      else [zeroExtend (.un .not (unsignedLess digitIndex lastIndex)) 63])
  let record := fun index time value => memory 0 (inputWord 1) (outputWord index) time value
  let mut receives := #[wideRemainderCursor (inputWord 3) (outputWord 1),
    record 3 (inputWord (if lower then 17 else 9)) (laneOutputs 7 4),
    record 4 (inputWord (if lower then 18 else 10)) (laneInputs 5 4)]
  let mut sends := #[record 3 (inputWord 3) (laneOutputs 7 4),
    record 4 (inputWord 3) (laneInputs 5 4)]
  if lower then
    receives := receives ++ #[record 5 (inputWord 19) (laneInputs 9 4),
      record 6 (inputWord 20) (laneInputs 13 4)]
    sends := sends ++ #[record 5 (inputWord 3) (laneInputs 9 4),
      record 6 (inputWord 3) (laneInputs 13 4)]
  sends := sends.push (if last then
    #[constantWord 128,inputWord 0,inputWord 1,inputWord 2] ++ laneOutputs 11 6 ++ #[outputWord 0]
    else wideRemainderCursor (outputWord 0) (outputWord 2))
  let name := if lower then "wide_remainder_lower" else
    s!"wide_remainder_{if last then "finish" else "upper"}_{if increment then 1 else 0}"
  modexpComponent name (if lower then 21 else 11) ordinary guards receives sends

def wideRemainderComponents : Except String (Array NamedCircuit) := do
  return #[← wideRemainderBegin,← wideRemainderStep true false false,
    ← wideRemainderStep false false false,← wideRemainderStep false true false,
    ← wideRemainderStep false false true,← wideRemainderStep false true true]

end ZkEvm.Circuit
