import ZkEvm.Circuit.FrameReturn
import ZkEvm.Circuit.StoragePricing

/-! CALL-family preparation authenticates arguments and context, pays memory
immediately, reserves the result slot and caches the parent successor. Account
resolution and child entry consume the prepared tuple in separate stages. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive CallMemoryCase where
  | within | grow | pessimistic
  deriving DecidableEq

/-- Nonempty admitted byte geometry, before any21-bit word narrowing. -/
def callRangeWords (offset size : BVExpr 256) : BVExpr 23 :=
  let total : BVExpr 28 := .bin
    (.bin (zeroExtend (.extract 0 26 offset) 2) .add
      (zeroExtend (.extract 0 26 size) 2)) .add (.const 31)
  .bin (.extract 5 23 total) .and
    (.replicate 23 (anyBit (.extract 0 26 size)) rfl)

/-- Variables0–7 hot control;8 code;9–15 seven argument words;
16 context102;17–23 argument timestamps;24 context timestamp;
25 code timestamp;26 successor dispatch;27 paid words;28 source label;
29 expected growth gas;30–35 output/input quote gas,extent,failure. -/
def callPrepareOpcode (valueArguments : Bool) (memoryCase : CallMemoryCase) :
    Except String NamedCircuit := do
  let pessimistic := memoryCase == .pessimistic
  let grows := memoryCase == .grow
  let argumentCount := if valueArguments then 7 else 6
  let variant := if pessimistic then 0 else if grows then 2 else 1
  let label := scalarInput 28
  let opcode : BVExpr 8 := .extract 0 8 label
  let isCall := BVExpr.un .not (anyBit (.bin opcode .xor (.const 0xf1)))
  let context : BVExpr 256 := .var 16
  let amount : BVExpr 256 := if valueArguments then .var 11 else .const 0
  let staticFailure := BVExpr.bin (.bin isCall .and (anyBit amount)) .and
    (.extract 224 1 context)
  let baseFailure := BVExpr.bin (scalarLess stackHeight (scalarConstant argumentCount)) .or
    (scalarLess (scalarConstant 1024) stackHeight)
  let stackActive : BVExpr 1 := if pessimistic then .un .not baseFailure else .const 1
  let prefixActive := BVExpr.bin stackActive .and (.un .not staticFailure)
  let outputFailed : BVExpr 1 := .extract 0 1 (scalarInput 32)
  let inputFailed : BVExpr 1 := .extract 0 1 (scalarInput 35)
  let secondQuoteActive := BVExpr.bin prefixActive .and (.un .not outputFailed)
  let failed := if pessimistic then
    BVExpr.bin (.bin baseFailure .or staticFailure) .or (.bin outputFailed .or inputFailed)
    else .const 0
  let inputWords := callRangeWords (.var 12) (.var 13)
  let outputWords := callRangeWords (.var 14) (.var 15)
  let required := storageSelect (unsignedLess inputWords outputWords) outputWords inputWords
  let chargedBytes : BVExpr 256 := if grows then
    .shiftLeft (zeroExtend required 233) (.const (5 : BitVec 8)) else .const 0
  let admitted := BVExpr.un .not failed
  let codeIsActive := BVExpr.bin admitted .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated codeIsActive (instructionByte (.var 8) (scalarInput 4))
  let defined := opcodeDefined fetched
  let cachedDispatch := if pessimistic then scalarConstant 65536 else scalarInput 26
  let gas := if pessimistic then gated admitted (scalarInput 33)
    else if grows then scalarInput 29 else remainingGas
  let paid := if pessimistic then scalarChoice admitted (scalarInput 34) (scalarInput 27)
    else if grows then zeroExtend required 41 else scalarInput 27
  let inputNonempty := if pessimistic then anyBit (.var 13 : BVExpr 256)
    else anyBit (.extract 0 26 (.var 13 : BVExpr 256))
  let outputNonempty := if pessimistic then anyBit (.var 15 : BVExpr 256)
    else anyBit (.extract 0 26 (.var 15 : BVExpr 256))
  let ordinary := [add64 (scalarInput 3) (scalarConstant 1),
    gated admitted (add64 (scalarInput 4) (scalarConstant 1)),
    scalarChoice stackActive (scalarSubtract stackHeight (scalarConstant (argumentCount - 1))) (.const 0),
    paid,cachedDispatch,fetched,zeroExtend codeIsActive 63,zeroExtend stackActive 63,
    zeroExtend prefixActive 63,zeroExtend secondQuoteActive 63,zeroExtend failed 63,
    zeroExtend opcode 56,zeroExtend (.extract 128 32 (.var 10 : BVExpr 256)) 32,
    gated (.bin admitted .and inputNonempty) (zeroExtend (.extract 0 26 (.var 12 : BVExpr 256)) 38),
    gated admitted (zeroExtend (.extract 0 26 (.var 13 : BVExpr 256)) 38),
    gated (.bin admitted .and outputNonempty) (zeroExtend (.extract 0 26 (.var 14 : BVExpr 256)) 38),
    gated admitted (zeroExtend (.extract 0 26 (.var 15 : BVExpr 256)) 38),gas] ++ wordLimbs chargedBytes
  let mut guards := [carry (scalarInput 3),gated admitted (carry (scalarInput 4)),
    timestampGuard (scalarInput 24) (scalarInput 3),
    gated codeIsActive (timestampGuard (scalarInput 25) (scalarInput 3)),
    .bin label .xor (add64 (zeroExtend opcode 56) (scalarConstant (256 * variant))),
    zeroExtend (.un .not (byteMember opcode
      (if valueArguments then [0xf1,0xf2] else [0xf4,0xfa]))) 63,
    (if pessimistic then .const 0 else .bin fetched .xor (.bin (scalarInput 26) .and (scalarConstant 255))),
    (if pessimistic then .const 0 else .shiftRight (scalarInput 26) (.const (16 : BitVec 8)))]
  for argument in [:argumentCount] do
    guards := guards ++ [gated stackActive
      (timestampGuard (scalarInput (17 + argument)) (scalarInput 3))]
  if pessimistic then guards := guards ++ [zeroExtend (.bin admitted .and defined) 63]
  else
    guards := guards ++ [zeroExtend (.un .not defined) 63,zeroExtend baseFailure 63,zeroExtend staticFailure 63,
      gated inputNonempty (zeroExtend (anyBit (.extract 26 230 (.var 12 : BVExpr 256))) 63),
      gated outputNonempty (zeroExtend (anyBit (.extract 26 230 (.var 14 : BVExpr 256))) 63)]
    if !grows then guards := guards ++ [zeroExtend (unsignedLess
      (zeroExtend (.extract 0 21 (scalarInput 27)) 2) required) 63]
  let choose := fun bit yes no => PortWord.select bit yes no
  let arguments := if valueArguments then [9,10,11,12,13,14,15] else [9,10,12,13,14,15]
  let contextWords := laneInputs 40 4
  let mut receives := #[
    control (inputWord 55) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 54),
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 51) contextWords,
    memory 5 (inputWord 2) (outputWord 22) (inputWord 52) (laneInputs 8 4)]
  let mut sends := #[
    #[constantWord 28,inputWord 0,inputWord 3,outputWord 0,outputWord 11,
      inputWord 1,inputWord 2,outputWord 1,outputWord 17,outputWord 2,inputWord 7,
      outputWord 3,outputWord 4] ++ contextWords ++
      #[inputWord 16,inputWord 17,outputWord 12] ++ laneInputs 12 4 ++
      (if valueArguments then laneInputs 20 4 else Array.replicate 4 (constantWord 0)) ++
      #[outputWord 13,outputWord 14,outputWord 15,outputWord 16,outputWord 10],
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 3) contextWords,
    memory 5 (inputWord 2) (outputWord 22)
      (choose 6 (inputWord 3) (inputWord 52)) (laneInputs 8 4)]
  -- Code index has no arithmetic beyond dropping its low five bits.
  let codeIndex := BVExpr.shiftRight (scalarInput 4) (.const (5 : BitVec 8))
  -- Append it after the four charged-byte limbs, before all guards.
  let ordinary := ordinary ++ [codeIndex]
  for argument in [:argumentCount] do
    let argumentVariable := arguments[argument]!
    let before := laneInputs (8 + 4 * (argumentVariable - 8)) 4
    receives := receives.push (memory 3 (inputWord 1) (outputWord (23 + argument))
      (inputWord (44 + argument)) before)
    sends := sends.push (memory 3 (inputWord 1) (outputWord (23 + argument))
      (choose 7 (inputWord 3) (inputWord (44 + argument)))
      (if argument + 1 = argumentCount then chooseWords 7 (Array.replicate 4 (constantWord 0)) before else before))
  let ordinary := ordinary ++ (List.range argumentCount).map
    (fun argument => scalarSubtract stackHeight (scalarConstant (argument + 1)))
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ Array.replicate 9 256 ++ Array.replicate 19 64) expression
  let zero := constantWord 0
  let firstArguments := #[choose 8 (inputWord 5) zero,inputWord 54] ++
    chooseWords 8 (laneInputs 32 8) (Array.replicate 8 zero)
  let secondArguments := #[choose 9 (inputWord 57) zero,
      choose 9 (inputWord 58) (inputWord 54)] ++
    chooseWords 9 (laneInputs 24 8) (Array.replicate 8 zero)
  let calls : Array CircuitCall := if pessimistic then #[{
      callee := "memory_quote",arguments := firstArguments,
      results := #[inputWord 57,inputWord 58,inputWord 59] },{
      callee := "memory_quote",arguments := secondArguments,
      results := #[inputWord 60,inputWord 61,inputWord 62] }]
    else if grows then #[{
      callee := "memory_grow"
      arguments := #[inputWord 5,inputWord 54] ++ Array.replicate 4 zero ++ laneOutputs 18 4
      results := #[inputWord 56,outputWord 3] }]
    else #[]
  return {
    name := s!"opcode_family_call_{if valueArguments then "value" else "plain"}_{if pessimistic then "pessimistic" else s!"variant_{variant}"}"
    circuit
    receives
    sends
    calls
    zeroInputs := opcodeScalarBounds ++ copyScalarBounds 54 21 ++
      (Array.range 31).map (· + 40 * 64 + 225) ++
      (if pessimistic then #[] else
        (Array.range 230).map (· + 28 * 64 + 26) ++
        (Array.range 230).map (· + 36 * 64 + 26))
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def callPrepareWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for valueArguments in [true,false] do
    for memoryCase in [CallMemoryCase.within,.grow,.pessimistic] do
      workers := workers.push (← callPrepareOpcode valueArguments memoryCase)
  return workers

end ZkEvm.Circuit
