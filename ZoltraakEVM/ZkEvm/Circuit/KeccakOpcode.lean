import ZkEvm.Circuit.CopyOpcodes

/-! KECCAK256 authenticates and charges its byte range before requesting
the shared slice hash service. The permutation is a distinguished component.
Execution resumes after the digest replaces a reserved zero stack word. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def evmKeccakEmpty : Nat :=
  0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470

/-- Thirty gas plus six per rounded 32-byte word. The checked nonempty
length has 26 bits; the price keeps all of its bits before subtraction. -/
def keccakOpcodePrice (length : BVExpr 26) : BVExpr 64 :=
  let rounded : BVExpr 27 := .bin (zeroExtend length 1) .add (.const 31)
  let words : BVExpr 22 := .extract 5 22 rounded
  let sixfold : BVExpr 25 := .bin
    (.shiftLeft (zeroExtend words 3) (.const (2 : BitVec 8))) .add
    (.shiftLeft (zeroExtend words 3) (.const (1 : BitVec 8)))
  zeroExtend (.bin sixfold .add (.const 30)) 39

/-- Variables 0–7 are hot control, 8 the next code word, 9 the full
offset, 10 the full length, 11–13 previous timestamps, 14 the guessed
next label, 15 paid memory and 16–18 the memory helper's receipt.
Physical input words are 0–27. -/
def keccakOpcode (mode : CopyOpcodeMode) : Except String NamedCircuit := do
  let empty := mode == .empty
  let grow := mode == .grow
  let pessimistic := mode == .pessimistic
  let offsetWord : BVExpr 256 := .var 9
  let lengthWord : BVExpr 256 := if empty then .const 0 else .var 10
  let offset : BVExpr 26 := .extract 0 26 offsetWord
  let length : BVExpr 26 := .extract 0 26 lengthWord
  let nonempty := anyBit lengthWord
  let price := keccakOpcodePrice length
  let baseFailed := BVExpr.bin (scalarLess remainingGas (scalarConstant 30)) .or
    (.bin (scalarLess stackHeight (scalarConstant 2)) .or
      (scalarLess (scalarConstant 1024) stackHeight))
  let baseActive : BVExpr 1 := if pessimistic then .un .not baseFailed else .const 1
  let priceFailed := scalarLess remainingGas price
  let priceActive : BVExpr 1 := if pessimistic then
    .bin baseActive .and (.un .not priceFailed) else .const 1
  let performed : BVExpr 1 := if pessimistic then .bin priceActive .and
    (.un .not (.extract 0 1 (scalarInput 18))) else .const 1
  let offsetActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin priceActive .and nonempty else .const 1
  let launch : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin performed .and nonempty else .const 1
  let oldMemory := zeroExtend (.extract 0 21 (scalarInput 15)) 43
  let endRounded : BVExpr 28 := .bin
    (.bin (zeroExtend offset 2) .add (zeroExtend length 2)) .add (.const 31)
  let required : BVExpr 23 := .extract 5 23 endRounded
  let memoryAfter := if pessimistic then scalarChoice performed (scalarInput 17) oldMemory
    else if grow then zeroExtend required 41 else oldMemory
  let afterPrice := scalarSubtract remainingGas price
  let instructionActive := BVExpr.bin performed .and
    (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated instructionActive (instructionByte (.var 8) (scalarInput 4))
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),
    add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract stackHeight (scalarConstant 1),afterPrice,memoryAfter,
    scalarSubtract stackHeight (scalarConstant 1),
    scalarSubtract stackHeight (scalarConstant 2),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend baseActive 63,zeroExtend offsetActive 63,zeroExtend performed 63,
    zeroExtend instructionActive 63,gated launch (zeroExtend offset 38),
    gated launch (zeroExtend length 38),gated priceActive afterPrice,
    zeroExtend offset 38,zeroExtend length 38]
  let mut guards := [carry (scalarInput 3),
    gated performed (carry (scalarInput 4)),
    gated baseActive (timestampGuard (scalarInput 12) (scalarInput 3)),
    gated instructionActive (timestampGuard (scalarInput 13) (scalarInput 3))]
  if !empty then guards := guards ++ [gated offsetActive
    (timestampGuard (scalarInput 11) (scalarInput 3))]
  if pessimistic then guards := guards ++ [
    borrow (scalarInput 3) (scalarConstant 1),
    zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
  else
    guards := guards ++ [zeroExtend baseFailed 63,zeroExtend priceFailed 63,
      .bin fetched .xor (.bin (scalarInput 14) .and (scalarConstant 255)),
      .shiftRight (scalarInput 14) (.const (16 : BitVec 8))]
    if !empty then guards := guards ++ [zeroExtend (.un .not (anyBit length)) 63]
    if mode == .within then guards := guards ++ [zeroExtend
      (unsignedLess (zeroExtend (.extract 0 21 (scalarInput 15)) 2) required) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ #[256,256,256] ++ Array.replicate 8 64) expression
  let zeros := Array.replicate 4 (constantWord 0)
  let canonicalOffset := #[outputWord 16,constantWord 0,constantWord 0,constantWord 0]
  let canonicalLength := #[outputWord 17,constantWord 0,constantWord 0,constantWord 0]
  let lengthBefore := if empty then zeros else if pessimistic then laneInputs 16 4 else canonicalLength
  let offsetBefore := if pessimistic then laneInputs 12 4 else canonicalOffset
  let lengthAfter := if empty then
      (List.range 4).toArray.map (fun limb => constantWord ((evmKeccakEmpty / 2^(64 * limb)) % 2^64))
    else if pessimistic then chooseWords 11 zeros lengthBefore else zeros
  let mut receives := #[
    control (constantWord (0x20 + 256 * mode.variant))
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 24),
    memory 3 (inputWord 1) (outputWord 6) (inputWord 21) lengthBefore,
    memory 5 (inputWord 2) (outputWord 7) (inputWord 22) (laneInputs 8 4)]
  let mut sends := #[
    memory 3 (inputWord 1) (outputWord 6)
      (.select 9 (inputWord 3) (inputWord 21)) lengthAfter,
    memory 5 (inputWord 2) (outputWord 7)
      (.select 12 (inputWord 3) (inputWord 22)) (laneInputs 8 4)]
  if !empty then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 5) (inputWord 20) offsetBefore)
    sends := sends.push (memory 3 (inputWord 1) (outputWord 5)
      (.select 10 (inputWord 3) (inputWord 20)) offsetBefore)
  let postGas := if pessimistic then constantWord 0 else if grow then inputWord 25 else outputWord 3
  if empty then
    sends := sends.push (control (inputWord 23) (outputWord 0) (outputWord 1)
      postGas (outputWord 2) (outputWord 4))
  else
    sends := sends ++ #[
      #[constantWord 32,inputWord 0,inputWord 3,outputWord 0,constantWord 0,
        inputWord 1,outputWord 13,outputWord 14],
      #[constantWord 35,inputWord 0,inputWord 3,inputWord 1,inputWord 2,
        (.select 11 (outputWord 1) (inputWord 4)),postGas,
        (.select 11 (outputWord 2) (inputWord 6)),inputWord 7,outputWord 4,
        (if pessimistic then constantWord 65536 else inputWord 23),outputWord 11]]
  let offsetArguments := if pessimistic then laneInputs 12 4 else canonicalOffset
  let lengthArguments := if pessimistic then laneInputs 16 4 else canonicalLength
  let calls : Array CircuitCall := if grow || pessimistic then #[{
    callee := if pessimistic then "memory_quote" else "memory_grow"
    arguments := #[outputWord 15,inputWord 24] ++ offsetArguments ++ lengthArguments
    results := if pessimistic then #[inputWord 25,inputWord 26,inputWord 27]
      else #[inputWord 25,outputWord 4] }]
    else #[]
  return {
    name := s!"opcode_32_{if pessimistic then "pessimistic" else s!"variant_{mode.variant}"}"
    circuit
    receives
    sends
    calls
    zeroInputs := opcodeScalarBounds ++ copyOpcodeInputBound 24 21
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- Completion consumes its private saved control and writes the digest
over the exact zero reserved by the entry worker. A failed entry instead
uses a cancelling stack pair and resumes the shared fault component. -/
def keccakOpcodeResume : Except String NamedCircuit := do
  let clock := scalarInput 11
  let performed := .extract 0 1 (scalarInput 10)
  let ordinary := [add64 clock (scalarConstant 1),
    scalarSubtract (scalarInput 6) (scalarConstant 1),zeroExtend performed 63]
  let guards := [carry clock,timestampGuard (scalarInput 1) clock]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 16 64) expression
  let zeros := Array.replicate 4 (constantWord 0)
  return {
    name := "opcode_keccak_resume"
    circuit
    receives := #[
      #[constantWord 35,inputWord 0,inputWord 1,inputWord 2,inputWord 3,inputWord 4,
        inputWord 5,inputWord 6,inputWord 7,inputWord 8,inputWord 9,inputWord 10],
      #[constantWord 34,inputWord 0,inputWord 1,inputWord 11] ++ laneInputs 12 4,
      memory 3 (inputWord 2) (outputWord 1) (inputWord 1) zeros]
    sends := #[
      #[constantWord 2,inputWord 9,inputWord 0,outputWord 0,inputWord 2,inputWord 3,
        inputWord 4,inputWord 5,inputWord 6,inputWord 7,inputWord 8],
      memory 3 (inputWord 2) (outputWord 1)
        (.select 2 (inputWord 11) (inputWord 1)) (chooseWords 2 (laneInputs 12 4) zeros)]
    zeroOutputs := (Array.range 128).map (· + 192) }

def keccakOpcodeWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for mode in [CopyOpcodeMode.within,.grow,.empty,.pessimistic] do
    workers := workers.push (← keccakOpcode mode)
  workers := workers.push (← keccakOpcodeResume)
  return workers

end ZkEvm.Circuit
