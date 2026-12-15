import ZkEvm.Circuit.Integers

/-! Copy opcodes charge gas and authenticate their operands before handing
the byte range to the shared copy engine. The engine receives one cursor
and one saved execution-control tuple, and resumes only after completion. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive CopyOpcodeKind where
  | memory | code | calldata | returndata
  deriving DecidableEq

def CopyOpcodeKind.byte : CopyOpcodeKind → Nat
  | .memory => 0x5e | .code => 0x39 | .calldata => 0x37 | .returndata => 0x3e

inductive CopyOpcodeMode where
  | within | grow | empty | pessimistic
  deriving DecidableEq

def CopyOpcodeMode.variant : CopyOpcodeMode → Nat
  | .within => 1 | .grow => 2 | .empty => 3 | .pessimistic => 0

def copyOpcodeInputBound (word width : Nat) : Array Nat :=
  (Array.range (64 - width)).map (· + 64 * word + width)

/-- Base price plus three gas per rounded word, on the checked 26-bit
length domain. The result keeps all bits of the price before charging. -/
def copyOpcodePrice (length : BVExpr 26) : BVExpr 64 :=
  let rounded : BVExpr 27 := .bin (zeroExtend length 1) .add (.const 31)
  let words : BVExpr 22 := .extract 5 22 rounded
  let tripled : BVExpr 24 := .bin (.shiftLeft (zeroExtend words 2) (.const (1 : BitVec 8)))
    .add (zeroExtend words 2)
  zeroExtend (.bin tripled .add (.const 3)) 40

/-- Variables 0–7 are hot execution control. Variables 8–12 are next
code word, destination, source, length and slice descriptor. Variables
13–17 are their old timestamps; 18 is next dispatch, 19 paid memory,
20–22 the expected quote result and 23 the shared empty-family label.
In physical 64-bit words these are 0–7, 8–27 and 28–38 respectively. -/
def copyOpcode (kind : CopyOpcodeKind) (mode : CopyOpcodeMode)
    (sharedEmpty : Bool := false) : Except String NamedCircuit := do
  let memoryCopy := kind == .memory
  let strict := kind == .returndata
  let empty := mode == .empty
  let pessimistic := mode == .pessimistic
  let grow := mode == .grow
  let descriptorUsed := kind == .returndata || (kind == .calldata && !empty)
  let destinationWord : BVExpr 256 := .var 9
  let sourceWord : BVExpr 256 := .var 10
  let lengthWord : BVExpr 256 := if empty then .const 0 else .var 11
  let descriptor : BVExpr 256 := .var 12
  let destination : BVExpr 26 := .extract 0 26 destinationWord
  let source : BVExpr 26 := .extract 0 26 sourceWord
  let length : BVExpr 26 := .extract 0 26 lengthWord
  let oldMemory := zeroExtend (.extract 0 21 (scalarInput 19)) 43
  let nonempty := anyBit lengthWord
  let price := copyOpcodePrice length
  let priceFailed := scalarLess remainingGas price
  let baseFailed := BVExpr.bin (scalarLess remainingGas (scalarConstant 3)) .or
    (.bin (scalarLess stackHeight (scalarConstant 3)) .or
      (scalarLess (scalarConstant 1024) stackHeight))
  let baseActive : BVExpr 1 := if pessimistic then .un .not baseFailed else .const 1
  let priceActive : BVExpr 1 := if pessimistic then .bin baseActive .and (.un .not priceFailed) else .const 1
  let afterPrice := scalarSubtract remainingGas price
  let quoteGas := gated priceActive afterPrice
  let afterMemory : BVExpr 1 := if pessimistic then
    .bin priceActive .and (.un .not (.extract 0 1 (scalarInput 22))) else .const 1
  let sourceSize : BVExpr 64 := if kind == .code then scalarInput 7 else .extract 128 64 descriptor
  let sourceBase : BVExpr 64 := if kind == .code then .const 0 else .extract 64 64 descriptor
  let sourceOwner : BVExpr 64 := if memoryCopy then scalarInput 1
    else if kind == .code then scalarInput 2 else .extract 0 64 descriptor
  let sourceSpace : BVExpr 64 := if memoryCopy then .const 0
    else if kind == .code then .const 5 else .extract 192 64 descriptor
  let sourceLow : BVExpr 64 := .extract 0 64 sourceWord
  let sourceHigh := anyBit (.extract 64 192 sourceWord)
  let sourceEnd : BVExpr 65 := .bin (zeroExtend sourceLow 1) .add (zeroExtend length 39)
  let strictFailed : BVExpr 1 := if strict then .bin sourceHigh .or
    (unsignedLess (zeroExtend sourceSize 1) sourceEnd) else .const 0
  let performed : BVExpr 1 := if pessimistic then .bin afterMemory .and (.un .not strictFailed) else .const 1
  let destinationActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin priceActive .and nonempty else .const 1
  let sourceActive : BVExpr 1 := if empty then .const (if strict then 1 else 0) else
    if pessimistic then
      if memoryCopy then destinationActive else .bin afterMemory .and
        (if strict then .const 1 else nonempty)
    else .const 1
  let descriptorActive : BVExpr 1 := if !descriptorUsed then .const 0 else
    if pessimistic then .bin afterMemory .and (if strict then .const 1 else nonempty) else .const 1
  let insideSource := BVExpr.bin (.un .not sourceHigh) .and (scalarLess sourceLow sourceSize)
  let available := scalarSubtract sourceSize sourceLow
  let taken := scalarChoice (scalarLess available (zeroExtend length 38)) available (zeroExtend length 38)
  let validSource : BVExpr 26 := if memoryCopy || strict then length else
    .extract 0 26 (gated insideSource taken)
  let sourceAddress : BVExpr 64 := if memoryCopy then zeroExtend source 38 else
    scalarChoice insideSource (add64 sourceBase sourceLow) (add64 sourceBase sourceSize)
  let maximum : BVExpr 26 := if memoryCopy then
    .bin destination .xor (.bin (.bin destination .xor source) .and
      (.replicate 26 (unsignedLess destination source) rfl)) else destination
  let maximumWord : BVExpr 256 := if pessimistic then
      if memoryCopy then wordChoice (unsignedLess destinationWord sourceWord) sourceWord destinationWord
      else destinationWord
    else zeroExtend maximum 230
  let rangeEnd : BVExpr 28 := .bin (.bin (zeroExtend maximum 2) .add (zeroExtend length 2)) .add (.const 31)
  let required : BVExpr 23 := .extract 5 23 rangeEnd
  let memoryAfter := if pessimistic then scalarChoice performed (scalarInput 21) oldMemory
    else if grow then zeroExtend required 41 else oldMemory
  let sourceMemoryEnd : BVExpr 27 := .bin (zeroExtend source 1) .add (zeroExtend length 1)
  let backward : BVExpr 1 := if memoryCopy then .bin (unsignedLess source destination) .and
    (unsignedLess (zeroExtend destination 1) sourceMemoryEnd) else .const 0
  let launchActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin performed .and nonempty else .const 1
  let instructionActive := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated instructionActive (instructionByte (.var 8) (scalarInput 4))
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract stackHeight (scalarConstant 3),afterPrice,memoryAfter,
    scalarSubtract stackHeight (scalarConstant 1),scalarSubtract stackHeight (scalarConstant 2),
    scalarSubtract stackHeight (scalarConstant 3),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend instructionActive 63,zeroExtend baseActive 63,
    zeroExtend destinationActive 63,zeroExtend sourceActive 63,zeroExtend descriptorActive 63,
    zeroExtend performed 63,gated launchActive sourceOwner,gated launchActive sourceSpace,
    gated launchActive sourceAddress,gated launchActive (zeroExtend destination 38),
    gated launchActive (zeroExtend length 38),gated launchActive (zeroExtend validSource 38),
    zeroExtend (.bin launchActive .and backward) 63,quoteGas] ++ wordLimbs maximumWord
  let mut guards := [carry (scalarInput 3),
    gated performed (carry (scalarInput 4)),
    gated baseActive (timestampGuard (scalarInput 15) (scalarInput 3)),
    gated destinationActive (timestampGuard (scalarInput 13) (scalarInput 3)),
    gated sourceActive (timestampGuard (scalarInput 14) (scalarInput 3)),
    gated descriptorActive (timestampGuard (scalarInput 16) (scalarInput 3)),
    gated instructionActive (timestampGuard (scalarInput 17) (scalarInput 3))]
  if descriptorUsed then
    let allowedSpace := BVExpr.bin (.un .not (anyBit sourceSpace)) .or
      (.un .not (anyBit (.bin sourceSpace .xor (scalarConstant 2))))
    let descriptorEnd : BVExpr 65 := .bin (zeroExtend sourceBase 1) .add (zeroExtend sourceSize 1)
    let aliasesFrame := BVExpr.bin (.un .not (anyBit sourceSpace)) .and
      (.un .not (anyBit (.bin sourceOwner .xor (scalarInput 1))))
    guards := guards ++ [gated descriptorActive (zeroExtend (.un .not allowedSpace) 63),
      gated descriptorActive (zeroExtend (.extract 64 1 descriptorEnd) 63),
      gated descriptorActive (zeroExtend (.bin (anyBit sourceSize) .and aliasesFrame) 63)]
  if pessimistic then guards := guards ++ [borrow (scalarInput 3) (scalarConstant 1),
    zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
  else
    guards := guards ++ [zeroExtend baseFailed 63,zeroExtend priceFailed 63,
      .bin fetched .xor (.bin (scalarInput 18) .and (scalarConstant 255)),
      .shiftRight (scalarInput 18) (.const (16 : BitVec 8))]
    if strict then guards := guards ++ [zeroExtend strictFailed 63]
    if !empty then guards := guards ++ [zeroExtend (.un .not (anyBit length)) 63]
    if mode == .within then guards := guards ++ [zeroExtend
      (unsignedLess (zeroExtend (.extract 0 21 (scalarInput 19)) 2) required) 63]
  if sharedEmpty then
    let label := scalarInput 23
    let opcode : BVExpr 8 := .extract 0 8 label
    guards := guards ++ [
      .bin label .xor (.bin (scalarConstant (3 * 256)) .or (zeroExtend opcode 56)),
      zeroExtend (.un .not (byteMember opcode [0x37,0x39,0x5e])) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (#[64,64,64,64,64,64,64,64,256,256,256,256,256] ++ Array.replicate 11 64) expression
  let lengthValue := if empty then #[constantWord 0,constantWord 0,constantWord 0,constantWord 0]
    else laneInputs 20 4
  let codeValue := laneInputs 8 4
  let mut receives := #[
    control (if sharedEmpty then inputWord 38 else constantWord (kind.byte + 256 * mode.variant))
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 34),
    memory 3 (inputWord 1) (outputWord 7) (inputWord 30) lengthValue,
    memory 5 (inputWord 2) (outputWord 8) (inputWord 32) codeValue]
  let mut sends := #[
    memory 3 (inputWord 1) (outputWord 7) (.select 11 (inputWord 3) (inputWord 30)) lengthValue,
    memory 5 (inputWord 2) (outputWord 8) (.select 10 (inputWord 3) (inputWord 32)) codeValue]
  if !empty || strict then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 6) (inputWord 29) (laneInputs 16 4))
    sends := sends.push (memory 3 (inputWord 1) (outputWord 6)
      (.select 13 (inputWord 3) (inputWord 29)) (laneInputs 16 4))
  if !empty then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 5) (inputWord 28) (laneInputs 12 4))
    sends := sends.push (memory 3 (inputWord 1) (outputWord 5)
      (.select 12 (inputWord 3) (inputWord 28)) (laneInputs 12 4))
  if descriptorUsed then
    receives := receives.push (memory 4 (inputWord 1) (constantWord (if strict then 0x101 else 0x100))
      (inputWord 31) (laneInputs 24 4))
    sends := sends.push (memory 4 (inputWord 1) (constantWord (if strict then 0x101 else 0x100))
      (.select 14 (inputWord 3) (inputWord 31)) (laneInputs 24 4))
  let postGas := if pessimistic then constantWord 0 else if grow then inputWord 35 else outputWord 3
  if empty then
    sends := sends.push (control (inputWord 33) (outputWord 0) (outputWord 1) postGas
      (outputWord 2) (outputWord 4))
  else
    sends := sends ++ #[
      #[constantWord 17,inputWord 0,inputWord 3,outputWord 0,outputWord 17,outputWord 16,outputWord 18,
        inputWord 1,outputWord 19,outputWord 20,outputWord 21,outputWord 22],
      #[constantWord 7,inputWord 0,inputWord 3,
        (if pessimistic then constantWord 65536 else inputWord 33),inputWord 1,inputWord 2,
        (.select 15 (outputWord 1) (inputWord 4)),postGas,
        (.select 15 (outputWord 2) (inputWord 6)),inputWord 7,outputWord 4]]
  let calls := if pessimistic || grow then #[{
    callee := if pessimistic then "memory_quote" else "memory_grow"
    arguments := #[outputWord 23,inputWord 34] ++ laneOutputs 24 4 ++ laneInputs 20 4
    results := if pessimistic then #[inputWord 35,inputWord 36,inputWord 37]
      else #[inputWord 35,outputWord 4] : CircuitCall }] else #[]
  let mut bounds := opcodeScalarBounds ++ copyOpcodeInputBound 34 21
  if !pessimistic && !empty then
    bounds := bounds ++ (Array.range 230).map (· + 12 * 64 + 26) ++
      (Array.range 230).map (· + 20 * 64 + 26)
    if memoryCopy then bounds := bounds ++ (Array.range 230).map (· + 16 * 64 + 26)
  return {
    name := if sharedEmpty then "opcode_family_copy_empty" else
      s!"opcode_{kind.byte}_{if pessimistic then "pessimistic" else s!"variant_{mode.variant}"}"
    circuit
    zeroInputs := bounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends
    calls }

def copyOpcodeWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[]
  for kind in [CopyOpcodeKind.memory, .code, .calldata, .returndata] do
    for mode in [CopyOpcodeMode.within, .grow, .pessimistic] do
      result := result.push (← copyOpcode kind mode)
  result := result.push (← copyOpcode .memory .empty true)
  result := result.push (← copyOpcode .returndata .empty)
  return result

end ZkEvm.Circuit
