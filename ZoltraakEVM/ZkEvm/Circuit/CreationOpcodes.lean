import ZkEvm.Circuit.CallOpcodes
import ZkEvm.Circuit.CopyOpcodes

/-! CREATE and CREATE2 preparation authenticates operands and context,
charges initcode and memory immediately, reserves one zero result and caches
the successor. Account changes and child execution are separate stages. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- The admitted length is at most49152. Its rounded count needs12 bits;
the complete base-plus-word price fits16 bits for either creation opcode. -/
def creationOpcodePrice (length : BVExpr 16) (create2 : BVExpr 1) : BVExpr 64 :=
  let rounded : BVExpr 17 := .bin (zeroExtend length 1) .add (.const 31)
  let words : BVExpr 12 := .extract 5 12 rounded
  let twice : BVExpr 16 := .shiftLeft (zeroExtend words 4) (.const (1 : BitVec 8))
  let eightfold : BVExpr 16 := .shiftLeft (zeroExtend words 4) (.const (3 : BitVec 8))
  zeroExtend (.bin (storageSelect create2 eightfold twice) .add (.const 32000)) 48

/-- Variables0–7 are hot control;8 code;9 value;10 offset;11 length;
12 salt;13 context102;14–19 value/offset/length/salt/context/code timestamps;
20 next dispatch;21 paid words;22 source label;23–25 memory-helper result.
Physical input words are0–43. The source label pools CREATE and CREATE2. -/
def creationPrepareOpcode (mode : CopyOpcodeMode) : Except String NamedCircuit := do
  let empty := mode == .empty
  let grow := mode == .grow
  let pessimistic := mode == .pessimistic
  let label := scalarInput 22
  let opcode : BVExpr 8 := .extract 0 8 label
  let create2 := BVExpr.un .not (anyBit (.bin opcode .xor (.const 0xf5)))
  let argumentCount := add64 (scalarConstant 3) (zeroExtend create2 63)
  let lengthWord : BVExpr 256 := if empty then .const 0 else .var 11
  let offsetWord : BVExpr 256 := .var 10
  let length : BVExpr 16 := .extract 0 16 lengthWord
  let nonempty := anyBit lengthWord
  let context : BVExpr 256 := .var 13
  let staticFailure : BVExpr 1 := .extract 224 1 context
  let baseFailure := BVExpr.bin (scalarLess remainingGas (scalarConstant 32000)) .or
    (.bin (scalarLess stackHeight argumentCount) .or
      (scalarLess (scalarConstant 1024) stackHeight))
  let stackActive : BVExpr 1 := if pessimistic then .un .not baseFailure else .const 1
  let lengthFailure := BVExpr.bin (unsignedLess (.const 49152) length) .or
    (if pessimistic then anyBit (.extract 16 240 lengthWord) else .const 0)
  let price := creationOpcodePrice length create2
  let priceFailure := scalarLess remainingGas price
  let afterPrice := scalarSubtract remainingGas price
  let prefixActive : BVExpr 1 := if pessimistic then .bin stackActive .and
    (.bin (.un .not staticFailure) .and
      (.bin (.un .not lengthFailure) .and (.un .not priceFailure))) else .const 1
  let performed : BVExpr 1 := if pessimistic then .bin prefixActive .and
    (.un .not (.extract 0 1 (scalarInput 25))) else .const 1
  let offsetActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin stackActive .and nonempty else .const 1
  let saltActive := BVExpr.bin stackActive .and create2
  let sizeOverwrite := BVExpr.bin performed .and (.un .not create2)
  let saltOverwrite := BVExpr.bin performed .and create2
  let oldMemory := zeroExtend (.extract 0 21 (scalarInput 21)) 43
  let required := callRangeWords offsetWord (zeroExtend length 240)
  let memoryAfter := if pessimistic then scalarChoice performed (scalarInput 24) oldMemory
    else if grow then zeroExtend required 41 else oldMemory
  let gasAfter := if pessimistic then gated performed (scalarInput 23)
    else if grow then scalarInput 23 else afterPrice
  let postHeight := scalarSubtract stackHeight
    (add64 (scalarConstant 2) (zeroExtend create2 63))
  let instructionActive := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated instructionActive (instructionByte (.var 8) (scalarInput 4))
  let ordinary := [add64 (scalarInput 3) (scalarConstant 1),
    scalarChoice performed (add64 (scalarInput 4) (scalarConstant 1)) (scalarInput 4),
    scalarChoice performed postHeight stackHeight,gasAfter,memoryAfter,
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend stackActive 63,zeroExtend offsetActive 63,zeroExtend saltActive 63,
    zeroExtend performed 63,zeroExtend instructionActive 63,zeroExtend create2 63,
    zeroExtend sizeOverwrite 63,zeroExtend saltOverwrite 63,zeroExtend (.un .not performed) 63,
    zeroExtend opcode 56,gated (.bin performed .and nonempty) (zeroExtend (.extract 0 26 offsetWord) 38),
    gated performed (zeroExtend length 48),gated prefixActive afterPrice,
    zeroExtend (.extract 0 26 offsetWord) 38,zeroExtend length 48] ++
    (List.range 4).map (fun argument => scalarSubtract stackHeight (scalarConstant (argument + 1))) ++
    [zeroExtend prefixActive 63,zeroExtend (.bin prefixActive .and nonempty) 63]
  let mut guards := [carry (scalarInput 3),gated performed (carry (scalarInput 4)),
    timestampGuard (scalarInput 18) (scalarInput 3),
    gated instructionActive (timestampGuard (scalarInput 19) (scalarInput 3)),
    gated stackActive (timestampGuard (scalarInput 14) (scalarInput 3)),
    gated stackActive (timestampGuard (scalarInput 16) (scalarInput 3)),
    gated saltActive (timestampGuard (scalarInput 17) (scalarInput 3)),
    .bin label .xor (add64 (zeroExtend opcode 56) (scalarConstant (256 * mode.variant))),
    zeroExtend (.un .not (byteMember opcode [0xf0,0xf5])) 63]
  if !empty then guards := guards ++ [gated offsetActive
    (timestampGuard (scalarInput 15) (scalarInput 3))]
  if pessimistic then guards := guards ++ [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
  else
    guards := guards ++ [zeroExtend baseFailure 63,zeroExtend staticFailure 63,
      zeroExtend lengthFailure 63,zeroExtend priceFailure 63,
      zeroExtend (.un .not (opcodeDefined fetched)) 63,
      .bin fetched .xor (.bin (scalarInput 20) .and (scalarConstant 255)),
      .shiftRight (scalarInput 20) (.const (16 : BitVec 8))]
    if !empty then guards := guards ++ [zeroExtend (.un .not (anyBit length)) 63]
    if mode == .within then guards := guards ++ [zeroExtend
      (unsignedLess (zeroExtend (.extract 0 21 (scalarInput 21)) 2) required) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let zeros := Array.replicate 4 (constantWord 0)
  let choose := fun bit yes no => PortWord.select bit yes no
  let contextValue := laneInputs 28 4
  let value := laneInputs 12 4
  let offsetBefore := if pessimistic then laneInputs 16 4 else
    #[outputWord 20,constantWord 0,constantWord 0,constantWord 0]
  let lengthBefore := if empty then zeros else if pessimistic then laneInputs 20 4 else
    #[outputWord 21,constantWord 0,constantWord 0,constantWord 0]
  let saltBefore := laneInputs 24 4
  let mut receives := #[
    control (inputWord 40) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 39),
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 36) contextValue,
    memory 5 (inputWord 2) (outputWord 5) (inputWord 37) (laneInputs 8 4),
    memory 3 (inputWord 1) (outputWord 22) (inputWord 32) value,
    memory 3 (inputWord 1) (outputWord 24) (inputWord 34) lengthBefore,
    memory 3 (inputWord 1) (outputWord 25) (inputWord 35) saltBefore]
  let mut sends := #[
    #[constantWord 43,inputWord 0,inputWord 3,outputWord 0,outputWord 16,
      inputWord 1,inputWord 2,outputWord 1,outputWord 3,outputWord 2,inputWord 7,
      outputWord 4,(if pessimistic then constantWord 65536 else inputWord 38)] ++
      contextValue ++ value ++ chooseWords 12 saltBefore zeros ++
      #[outputWord 17,outputWord 18,outputWord 15],
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 3) contextValue,
    memory 5 (inputWord 2) (outputWord 5)
      (choose 11 (inputWord 3) (inputWord 37)) (laneInputs 8 4),
    memory 3 (inputWord 1) (outputWord 22) (choose 7 (inputWord 3) (inputWord 32)) value,
    memory 3 (inputWord 1) (outputWord 24) (choose 7 (inputWord 3) (inputWord 34))
      (chooseWords 13 zeros lengthBefore),
    memory 3 (inputWord 1) (outputWord 25) (choose 9 (inputWord 3) (inputWord 35))
      (chooseWords 14 zeros saltBefore)]
  if !empty then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 23) (inputWord 33) offsetBefore)
    sends := sends.push (memory 3 (inputWord 1) (outputWord 23)
      (choose 8 (inputWord 3) (inputWord 33)) offsetBefore)
  let quoteOffset := chooseWords 27 (if pessimistic then laneInputs 16 4 else offsetBefore) zeros
  let quoteLength := chooseWords 26 (if pessimistic then laneInputs 20 4 else lengthBefore) zeros
  -- An empty range ignores offset. A nonempty pessimistic quote uses only
  -- the full original offset already authenticated by its active stack read.
  let calls : Array CircuitCall := if grow || pessimistic then #[{
    callee := if pessimistic then "memory_quote" else "memory_grow"
    arguments := #[outputWord 19,inputWord 39] ++ quoteOffset ++ quoteLength
    results := if pessimistic then #[inputWord 41,inputWord 42,inputWord 43]
      else #[inputWord 41,outputWord 4] }] else #[]
  return {
    name := s!"opcode_family_creation_{if pessimistic then "pessimistic" else s!"variant_{mode.variant}"}"
    circuit := ← lower (Array.replicate 8 64 ++ Array.replicate 6 256 ++ Array.replicate 12 64) expression
    receives
    sends
    calls
    zeroInputs := opcodeScalarBounds ++ copyScalarBounds 39 21 ++
      (Array.range 31).map (· + 28 * 64 + 225)
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def creationPrepareWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for mode in [CopyOpcodeMode.within,.grow,.empty,.pessimistic] do
    workers := workers.push (← creationPrepareOpcode mode)
  return workers

end ZkEvm.Circuit
