import ZkEvm.Circuit.AccountOpcodes

/-! LOG0–LOG4 share one worker per conformation. The event is staged
in six coupled metadata words and its RAM snapshot is copied to a fresh
owner. Only the journaled count determines the final committed prefix. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

/-- Inputs 0–7 are hot control; variables 8–24 contain code, offset,
length, context, four topics, six prior metadata cells and three reserved
journal-value slots (ignored). Variables 25–44 are the timestamps, count, trail head,
allocator, a reserved former next-dispatch guess, paid memory and expected
memory-helper result. Source byte is canonical 0xa0|topics; topics≤4 remains checked. -/
def logOpcode (mode : CopyOpcodeMode) : Except String NamedCircuit := do
  let empty := mode == .empty
  let grow := mode == .grow
  let pessimistic := mode == .pessimistic
  let allocates := !empty
  let topics : BVExpr 3 := .extract 0 3 (scalarInput 41)
  let sourceByte := BVExpr.bin (scalarConstant 0xa0) .or (zeroExtend topics 61)
  let topicNumber := zeroExtend topics 61
  let popped := add64 topicNumber (scalarConstant 2)
  let topicPrice : BVExpr 12 := .bin
    (.bin (zeroExtend topics 9) .add (.const 1)) .mul (.const 375)
  let lengthWord : BVExpr 256 := if empty then .const 0 else .var 10
  let offsetWord : BVExpr 256 := .var 9
  let length : BVExpr 26 := .extract 0 26 lengthWord
  let offset : BVExpr 26 := .extract 0 26 offsetWord
  let nonempty := anyBit lengthWord
  let context : BVExpr 256 := .var 11
  let address : BVExpr 160 := .extract 0 160 context
  let writable := BVExpr.un .not (.extract 224 1 context)
  let bytePrice : BVExpr 32 := .shiftLeft (zeroExtend length 6) (.const (3 : BitVec 8))
  let price := zeroExtend (.bin bytePrice .add (zeroExtend topicPrice 20)) 32
  let baseFailed := BVExpr.bin (scalarLess remainingGas (zeroExtend topicPrice 52)) .or
    (.bin (scalarLess stackHeight popped) .or (scalarLess (scalarConstant 1024) stackHeight))
  let baseActive : BVExpr 1 := if pessimistic then .un .not baseFailed else .const 1
  let lengthActive : BVExpr 1 := if pessimistic then .bin baseActive .and writable else .const 1
  let priceFailed := scalarLess remainingGas price
  let priceActive : BVExpr 1 := if pessimistic then .bin lengthActive .and (.un .not priceFailed) else .const 1
  let performed : BVExpr 1 := if pessimistic then .bin priceActive .and
    (.un .not (.extract 0 1 (scalarInput 44))) else .const 1
  let offsetActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin priceActive .and nonempty else .const 1
  let topicActive := fun (index : Nat) => BVExpr.bin performed .and
    (unsignedLess (.const (.ofNat 3 index) : BVExpr 3) topics)
  let launchActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin performed .and nonempty else .const 1
  let afterPrice := scalarSubtract remainingGas price
  let oldMemory := zeroExtend (.extract 0 21 (scalarInput 40)) 43
  let roundedEnd : BVExpr 28 := .bin (.bin (zeroExtend offset 2) .add (zeroExtend length 2)) .add (.const 31)
  let required : BVExpr 23 := .extract 5 23 roundedEnd
  let roundedLength : BVExpr 27 := .bin (zeroExtend length 1) .add (.const 31)
  let payloadWords : BVExpr 22 := .extract 5 22 roundedLength
  let memoryAfter := if pessimistic then scalarChoice performed (scalarInput 43) oldMemory
    else if grow then zeroExtend required 41 else oldMemory
  let count : BVExpr 32 := .extract 0 32 (scalarInput 36)
  let incremented : BVExpr 33 := .bin (zeroExtend count 1) .add (.const 1)
  let sixCount : BVExpr 35 := .bin
    (.shiftLeft (zeroExtend count 3) (.const (1 : BitVec 8))) .add
    (.shiftLeft (zeroExtend count 3) (.const (2 : BitVec 8)))
  let instructionActive := performed
  let fetched := gated instructionActive (instructionByte (.var 8) (scalarInput 4))
  let undo := undoHeader (zeroExtend (scalarInput 0) 96) (.const 0) 17
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract stackHeight popped,afterPrice,memoryAfter,
    scalarSubtract stackHeight (scalarConstant 1),scalarSubtract stackHeight (scalarConstant 2)] ++
    (List.range 4).map (fun index => scalarSubtract stackHeight (scalarConstant (3 + index))) ++ [
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend baseActive 63,zeroExtend lengthActive 63,zeroExtend offsetActive 63,
    zeroExtend performed 63,zeroExtend instructionActive 63] ++
    (List.range 4).map (fun index => zeroExtend (topicActive index) 63) ++ [
    zeroExtend (.extract 128 32 address) 32,
    scalarChoice performed (zeroExtend (.extract 0 32 incremented) 32) (zeroExtend count 32),
    add64 (scalarInput 37) (scalarConstant 1),add64 (scalarInput 38) (scalarConstant 1)] ++
    (List.range 6).map (fun index => zeroExtend (.bin sixCount .add (.const (.ofNat 35 index))) 29) ++ [
    gated launchActive (scalarInput 38),gated launchActive (zeroExtend length 38),topicNumber,
    gated launchActive (zeroExtend payloadWords 42),gated launchActive (zeroExtend offset 38),
    gated launchActive (zeroExtend length 38),gated priceActive afterPrice] ++ wordLimbs undo ++ [sourceByte]
  let previousJournalFrontier : BVExpr 64 := scalarInput 45
  let currentJournalClock : BVExpr 64 := scalarInput 3
  let mut guards := [journalFrontierGuard previousJournalFrontier currentJournalClock,carry (scalarInput 3),gated performed (carry (scalarInput 4)),
    zeroExtend (unsignedLess (.const 4 : BVExpr 3) topics) 63,
    gated baseActive (timestampGuard (scalarInput 27) (scalarInput 3)),
    gated lengthActive (timestampGuard (scalarInput 26) (scalarInput 3)),
    gated performed (timestampGuard (scalarInput 32) (scalarInput 3)),
    gated performed (timestampGuard (scalarInput 33) (scalarInput 3)),
    gated performed (timestampGuard (scalarInput 35) (scalarInput 3)),
    gated performed (carry (scalarInput 37)),
    gated performed (zeroExtend (.extract 32 1 incremented) 63),
    gated launchActive (zeroExtend (.extract 21 1 payloadWords) 63),
    gated instructionActive (timestampGuard (scalarInput 34) (scalarInput 3))] ++
    (List.range 4).map (fun index =>
      gated (topicActive index) (timestampGuard (scalarInput (28 + index)) (scalarInput 3)))
  if !empty then guards := guards ++ [gated offsetActive (timestampGuard (scalarInput 25) (scalarInput 3))]
  if allocates then guards := guards ++ [carry (scalarInput 38),
    zeroExtend (.un .not (anyBit (scalarInput 38))) 63,
    zeroExtend (.un .not (anyBit (.bin (scalarInput 38) .xor (scalarInput 1)))) 63]
  if pessimistic then guards := guards ++ [borrow (scalarInput 3) (scalarConstant 1),
    zeroExtend (.bin performed .and (opcodeDefined fetched)) 63,
    gated performed (zeroExtend (anyBit (.extract 26 230 lengthWord)) 63),
    gated (.bin performed .and nonempty) (zeroExtend (anyBit (.extract 26 230 offsetWord)) 63)]
  else
    guards := guards ++ [zeroExtend baseFailed 63,zeroExtend priceFailed 63,
      zeroExtend (.un .not writable) 63]
    if !empty then guards := guards ++ [zeroExtend (.un .not (anyBit length)) 63]
    if mode == .within then guards := guards ++ [zeroExtend
      (unsignedLess (zeroExtend (.extract 0 21 (scalarInput 40)) 2) required) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ Array.replicate 17 256 ++ Array.replicate 20 64 ++ #[64]) expression
  let choose := fun selector yes no => PortWord.select selector yes no
  let code := laneInputs 8 4
  let contextValue := laneInputs 20 4
  let zeros := Array.replicate 4 (constantWord 0)
  let lengthValue := if empty then zeros else laneInputs 16 4
  let countBefore := #[inputWord 87,constantWord 0,constantWord 0,constantWord 0]
  let countPort := fun time value => kvPort (constantWord 17)
    #[inputWord 0,constantWord 0,constantWord 0] (constantWord 0) zeros time value
  let mut receives := #[
    control (outputWord 43) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 91),
    memory 3 (inputWord 1) (outputWord 6) (inputWord 77) lengthValue,
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 78) contextValue,
    memory 5 (inputWord 2) (outputWord 11) (inputWord 85) code,
    countPort (inputWord 86) countBefore,accountJournalHead (inputWord 96) (inputWord 88)]
  let mut sends := #[
    memory 3 (inputWord 1) (outputWord 6) (choose 14 (inputWord 3) (inputWord 77)) lengthValue,
    memory 4 (inputWord 1) (constantWord 0x102) (choose 13 (inputWord 3) (inputWord 78)) contextValue,
    memory 5 (inputWord 2) (outputWord 11) (choose 17 (inputWord 3) (inputWord 85)) code,
    countPort (choose 16 (inputWord 3) (inputWord 86))
      #[outputWord 23,constantWord 0,constantWord 0,constantWord 0],
    accountJournalHead (outputWord 0) (choose 16 (outputWord 24) (inputWord 88))]
  if !empty then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 5) (inputWord 76) (laneInputs 12 4))
    sends := sends.push (memory 3 (inputWord 1) (outputWord 5)
      (choose 15 (inputWord 3) (inputWord 76)) (laneInputs 12 4))
  for index in [:4] do
    let value := laneInputs (24 + 4 * index) 4
    receives := receives.push (memory 3 (inputWord 1) (outputWord (7 + index)) (inputWord (79 + index)) value)
    sends := sends.push (memory 3 (inputWord 1) (outputWord (7 + index))
      (choose (18 + index) (inputWord 3) (inputWord (79 + index))) value)
  for cell in [:6] do
    let before := laneInputs (40 + 4 * cell) 4
    let after := if cell == 0 then #[inputWord 20,inputWord 21,outputWord 22,constantWord 0]
      else if cell == 1 then #[outputWord 32,outputWord 33,outputWord 34,constantWord 0]
      else chooseWords (18 + cell - 2) (laneInputs (24 + 4 * (cell - 2)) 4) zeros
    receives := receives.push (memory 21 (inputWord 0) (outputWord (26 + cell)) (inputWord 83) before)
    sends := sends.push (memory 21 (inputWord 0) (outputWord (26 + cell))
      (choose 16 (inputWord 3) (inputWord 83)) (chooseWords 16 after before))
  for cell in [:3] do
    let before := Array.replicate 4 (constantWord 0)
    let after := if cell == 0 then laneOutputs 39 4 else if cell == 1 then zeros else countBefore
    receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 88) (inputWord 84) before)
    sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 88)
      (choose 16 (inputWord 3) (inputWord 84)) (chooseWords 16 after before))
  if allocates then
    receives := receives.push #[constantWord 27,inputWord 89]
    sends := sends ++ #[#[constantWord 27,outputWord 25],
      #[constantWord 5,constantWord 0,inputWord 0,inputWord 89,outputWord 35,constantWord (2^64-1)]]
  let postGas := if pessimistic then constantWord 0 else if grow then inputWord 93 else outputWord 3
  if empty then
    sends := sends.push (control (outputWord 12) (outputWord 0) (outputWord 1)
      postGas (outputWord 2) (outputWord 4))
  else
    sends := sends ++ #[
      #[constantWord 17,inputWord 0,inputWord 3,outputWord 0,constantWord 0,inputWord 1,outputWord 36,
        inputWord 89,constantWord 0,outputWord 37,outputWord 37,constantWord 0],
      #[constantWord 7,inputWord 0,inputWord 3,
        (if pessimistic then constantWord 65536 else outputWord 12),inputWord 1,inputWord 2,
        (choose 16 (outputWord 1) (inputWord 4)),postGas,
        (choose 16 (outputWord 2) (inputWord 6)),inputWord 7,outputWord 4]]
  let calls := if pessimistic || grow then #[{
    callee := if pessimistic then "memory_quote" else "memory_grow"
    arguments := #[outputWord 38,inputWord 91] ++ laneInputs 12 4 ++ laneInputs 16 4
    results := if pessimistic then #[inputWord 93,inputWord 94,inputWord 95]
      else #[inputWord 93,outputWord 4] : CircuitCall }] else #[]
  let mut bounds := opcodeScalarBounds ++ copyScalarBounds 91 21 ++ copyScalarBounds 87 32 ++
    ((Array.range 31).map (· + 20 * 64 + 225))
  if !pessimistic && !empty then bounds := bounds ++
    ((Array.range 230).map (· + 12 * 64 + 26)) ++ ((Array.range 230).map (· + 16 * 64 + 26))
  return {
    name := opcodeRangeComponentName 0xa0 0xa4 (if pessimistic then "pessimistic" else s!"variant_{mode.variant}")
    circuit
    zeroInputs := bounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends
    calls }

/-- Four LOG family bodies. Metadata declarations use the shared scratch family. -/
def logOpcodeWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[]
  for mode in [CopyOpcodeMode.within,.grow,.empty,.pessimistic] do
    result := result.push (← logOpcode mode)
  return result

end ZkEvm.Circuit
