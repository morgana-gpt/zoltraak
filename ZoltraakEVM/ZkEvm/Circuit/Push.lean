import ZkEvm.Circuit.Stack

/-! PUSH1–PUSH32 share two normal workers and one pessimistic worker.
Immediate bytes and the next opcode use the same raw-code words.
The generic worker masks missing immediate bytes and returns STOP at EOF. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Mode 1 keeps the immediate and next opcode in one existing code
word. Mode 2 handles every alignment and truncation. Mode 0 handles
stack/gas failure or an undefined next byte. The input layout matches
stackRearrange, with two raw-code words and an old destination word. -/
def pushFamily (mode : Fin 3) : Except String NamedCircuit := do
  let pessimistic := mode.val == 0
  let direct := mode.val == 1
  let label := scalarInput 16
  let ordinal : BVExpr 5 := .extract 0 5 label
  let width : BVExpr 6 := .bin (zeroExtend ordinal 1) .add (.const 1)
  let offset : BVExpr 5 := .extract 0 5 (scalarInput 4)
  let endOffset : BVExpr 6 := .bin (zeroExtend offset 1) .add width
  let crosses := BVExpr.extract 5 1 endOffset
  let first : BVExpr 256 := .var 8
  let second : BVExpr 256 := .var 9
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow (scalarInput 5) (scalarConstant 3)) .or
      (borrow (scalarConstant 1023) (scalarInput 6))
  let performed : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let next := add64 (scalarInput 4) (zeroExtend width 58)
  let after := add64 next (scalarConstant 1)
  let wide : BVExpr 65 := .bin (.bin (zeroExtend (scalarInput 4) 1) .add
    (zeroExtend width 59)) .add (.const 1)
  let index := BVExpr.shiftRight (scalarInput 4) (.const (5 : BitVec 8))
  let nextIndex := add64 index (scalarConstant 1)
  let secondStart := BVExpr.shiftLeft nextIndex (.const (5 : BitVec 8))
  let firstActive := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let secondActive := BVExpr.bin (.bin performed .and crosses) .and (codeActive secondStart (scalarInput 7))
  let fetchActive := BVExpr.bin performed .and (codeActive next (scalarInput 7))
  let instruction := if direct then first else wordChoice crosses second first
  let fetched := gated fetchActive (instructionByte instruction next)
  let right : BVExpr 8 := .append (sub (.const 31) ordinal) (.const (0 : BitVec 3)) rfl
  let pushed := if direct then
      let shift : BVExpr 8 := .append (sub (.const 0) (.extract 0 5 endOffset)) (.const (0 : BitVec 3)) rfl
      .bin (.shiftRight first shift) .and (.shiftRight (.const (~~~(0 : BitVec 256))) right)
    else
      let shift : BVExpr 8 := .append offset (.const (0 : BitVec 3)) rfl
      let opposite : BVExpr 9 := sub (.const 256) (zeroExtend shift 1)
      let window := BVExpr.bin (.shiftLeft first shift) .or (.shiftRight second opposite)
      let available := scalarChoice (codeActive (scalarInput 4) (scalarInput 7))
        (sub (scalarInput 7) (scalarInput 4)) (scalarConstant 0)
      let short : BVExpr 1 := .extract 0 1 (borrow available (zeroExtend width 58))
      let take : BVExpr 6 := .extract 0 6 (scalarChoice short available (zeroExtend width 58))
      let takeBits : BVExpr 9 := .append take (.const (0 : BitVec 3)) rfl
      let mask : BVExpr 256 := .un .not (.shiftRight (.const (~~~(0 : BitVec 256))) takeBits)
      .shiftRight (.bin window .and mask) right
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1), after,
    sub (scalarInput 5) (scalarConstant 3), add64 (scalarInput 6) (scalarConstant 1),
    scalarInput 6,index,nextIndex,fetched,zeroExtend performed 63,
    zeroExtend firstActive 63,zeroExtend secondActive 63] ++ wordLimbs pushed
  let guards := [
    .bin label .xor (.bin (scalarConstant (0x60 + 256 * mode.val)) .or (zeroExtend ordinal 59)),
    carry (scalarInput 3),borrow (scalarInput 3) (scalarConstant 1),
    gated performed (zeroExtend (.extract 64 1 wide) 63),
    gated firstActive (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 11)),
    gated performed (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 13))] ++
    (if direct then [
      zeroExtend (.extract 6 1 (sub (.const (31 : BitVec 7)) (zeroExtend endOffset 1))) 63,
      zeroExtend (.un .not fetchActive) 63]
     else [gated secondActive (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 12))]) ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
     else [zeroExtend failed 63,
       .bin fetched .xor (.bin (scalarInput 14) .and (scalarConstant 255)),
       .shiftRight (scalarInput 14) (.const (16 : BitVec 8))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,256,64,64,64,64,64,64] expr
  let codeFirst := laneInputs 8 4
  let codeSecond := laneInputs 12 4
  let oldStack := laneInputs 16 4
  let choose := fun yes no => PortWord.select 8 yes no
  let mut receives := #[
    control (inputWord 25) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 24),
    memory 5 (inputWord 2) (outputWord 5) (inputWord 20) codeFirst,
    memory 3 (inputWord 1) (outputWord 4) (inputWord 22) oldStack]
  let mut sends := #[
    control (if pessimistic then constantWord 65536 else inputWord 23)
      (outputWord 0) (choose (outputWord 1) (inputWord 4))
      (if pessimistic then constantWord 0 else outputWord 2)
      (choose (outputWord 3) (inputWord 6)) (inputWord 24),
    memory 5 (inputWord 2) (outputWord 5) (.select 9 (inputWord 3) (inputWord 20)) codeFirst,
    memory 3 (inputWord 1) (outputWord 4) (choose (inputWord 3) (inputWord 22))
      (chooseWords 8 (laneOutputs 11 4) oldStack)]
  if !direct then
    receives := receives.push (memory 5 (inputWord 2) (outputWord 6) (inputWord 21) codeSecond)
    sends := sends.push (memory 5 (inputWord 2) (outputWord 6) (.select 10 (inputWord 3) (inputWord 21)) codeSecond)
  return {
    name := s!"opcode_family_push_{if pessimistic then "pessimistic" else s!"variant_{mode.val}"}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def pushComponents : Except String (Array NamedCircuit) := do
  let mut result ← stackComponents
  for mode in List.finRange 3 do result := result.push (← pushFamily mode)
  return result

end ZkEvm.Circuit
