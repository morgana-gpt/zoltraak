import ZkEvm.Circuit.MemoryOpcodes
import ZkEvm.EVM.Lowering.Table

/-! One pessimistic component per arithmetic opcode. It accepts an
actual stack/gas failure, or a completed operation whose next byte is
undefined. All of them enter the same fault component at label 65536.
No component is registered for an undefined byte. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def opcodeMask : BitVec 256 := .ofNat 256 <|
  (List.range 256).foldl (fun mask opcode =>
    if (EVM.Ports.opcodeProfile opcode).done.isEmpty then mask else mask + 2^opcode) 0

def opcodeDefined (byte : BVExpr 64) : BVExpr 1 :=
  .extract 0 1 (.shiftRight (.const opcodeMask) (.extract 0 8 byte))

def wordChoice (condition : BVExpr 1) (yes no : BVExpr 256) : BVExpr 256 :=
  .bin no .xor (.bin (.bin yes .xor no) .and (.replicate 256 condition rfl))

def arithmeticValue (opcode : Nat) : BVExpr 256 :=
  let top : BVExpr 256 := .var 9
  let lower : BVExpr 256 := .var 10
  if opcode = 0x01 then (rippleAdd top lower).1
  else if opcode = 0x03 then rippleSubtract top lower
  else if opcode = 0x16 then .bin top .and lower
  else if opcode = 0x17 then .bin top .or lower
  else if opcode = 0x18 then .bin top .xor lower
  else if opcode = 0x15 then zeroExtend (.un .not (wordNonzero top)) 255
  else if opcode = 0x19 then .un .not top
  else if opcode = 0x1e then .un .clz top
  else if 0x10 ≤ opcode && opcode ≤ 0x14 then comparison opcode top lower
  else if opcode = 0x0b || opcode = 0x1a then
    let high := wordNonzero (.shiftRight top (.const (5 : BitVec 8)))
    wordChoice high (if opcode = 0x0b then lower else .const 0) (indexedByte opcode top lower)
  else
    let high := wordNonzero (.shiftRight top (.const (8 : BitVec 8)))
    let low : BVExpr 8 := .extract 0 8 top
    let shifted := if opcode = 0x1b then BVExpr.shiftLeft lower low
      else if opcode = 0x1c then .shiftRight lower low else .arithShiftRight lower low
    let large : BVExpr 256 := if opcode = 0x1d then .replicate 256 (.extract 255 1 lower) rfl else .const 0
    wordChoice high large shifted

def arithmeticPessimistic (opcode : Nat)
    (operationOverride : Option (BVExpr 256) := none)
    (chargeOverride : Option Nat := none) (additionalWidths : Array Nat := #[])
    (calls : Array CircuitCall := #[]) : Except String NamedCircuit := do
  let unary := opcode = 0x15 || opcode = 0x19 || opcode = 0x1e
  let cost := chargeOverride.getD (if opcode = 0x0b || opcode = 0x1e then 5 else 3)
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow remainingGas (scalarConstant cost)) .or
      (.bin (borrow stackHeight (scalarConstant (if unary then 1 else 2))) .or
        (borrow (scalarConstant 1024) stackHeight))
  let performed := BVExpr.un .not failed
  let active := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let top : BVExpr 256 := .var 9
  let lower : BVExpr 256 := .var 10
  let result := operationOverride.getD (arithmeticValue opcode)
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    (if unary then stackHeight else scalarSubtract stackHeight (scalarConstant 1)),
    scalarSubtract stackHeight (scalarConstant 1), scalarSubtract stackHeight (scalarConstant 2),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8))] ++
    wordLimbs (if unary then result else top) ++ wordLimbs (if unary then lower else result) ++
    [zeroExtend performed 63, zeroExtend active 63, fetched]
  let guards := [
    carry (scalarInput 3), borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry (scalarInput 4)),
    gated performed (timestampGuard (scalarInput 11) (scalarInput 3)),
    gated active (timestampGuard (scalarInput 13) (scalarInput 3)),
    zeroExtend (.bin performed .and (opcodeDefined fetched)) 63] ++
    (if unary then [] else [gated performed
      (timestampGuard (scalarInput 12) (scalarInput 3))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← Circuit.lower (#[64,64,64,64,64,64,64,64,256,256,256,64,64,64,64] ++ additionalWidths) expr
  let choose := fun yes no => PortWord.select 14 yes no
  let topBefore := laneInputs 12 4
  let topAfter := if unary then chooseWords 14 (laneOutputs 6 4) topBefore else topBefore
  let code := laneInputs 8 4
  let mut receives := #[
    control (constantWord opcode) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 23),
    memory 3 (inputWord 1) (outputWord 3) (inputWord 20) topBefore,
    memory 5 (inputWord 2) (outputWord 5) (inputWord 22) code]
  let mut sends := #[
    control (constantWord 65536) (outputWord 0) (choose (outputWord 1) (inputWord 4))
      (constantWord 0) (choose (outputWord 2) (inputWord 6)) (inputWord 23),
    memory 3 (inputWord 1) (outputWord 3) (choose (inputWord 3) (inputWord 20)) topAfter,
    memory 5 (inputWord 2) (outputWord 5) (.select 15 (inputWord 3) (inputWord 22)) code]
  if !unary then
    let previous := laneInputs 16 4
    receives := receives.push (memory 3 (inputWord 1) (outputWord 4) (inputWord 21) previous)
    sends := sends.push (memory 3 (inputWord 1) (outputWord 4)
      (choose (inputWord 3) (inputWord 21)) (chooseWords 14 (laneOutputs 10 4) previous))
  return {
    name := opcodeComponentName opcode "pessimistic"
    circuit
    calls
    zeroInputs := opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    sends
    receives }

/-- One exceptional worker for each memory opcode, shared across all
alignments and growth amounts. The offset read stays active before a
dynamic memory failure, because that failure depends on its actual value. -/
def memoryPessimistic (opcode : MemoryOpcode) : Except String NamedCircuit := do
  let isLoad := opcode == .load
  let isByte := opcode == .storeByte
  let offset : BVExpr 256 := .var 9
  let value : BVExpr 256 := .var 10
  let first : BVExpr 256 := .var 11
  let second : BVExpr 256 := .var 12
  let low : BVExpr 5 := .extract 0 5 offset
  let shift : BVExpr 8 := .append low (.const (0 : BitVec 3)) rfl
  let opposite : BVExpr 9 := sub (.const 256) (zeroExtend shift 1)
  let baseFailed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow remainingGas (scalarConstant 3)) .or
      (.bin (borrow stackHeight (scalarConstant (if isLoad then 1 else 2))) .or
        (borrow (scalarConstant 1024) stackHeight))
  let stackActive := BVExpr.un .not baseFailed
  let performed := BVExpr.bin stackActive .and (.un .not (.extract 0 1 (scalarInput 22)))
  let secondActive : BVExpr 1 := if isByte then .const 0 else
    .bin performed .and (nonzeroBits low)
  let active := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let loaded := BVExpr.bin (.shiftLeft first shift) .or (.shiftRight second opposite)
  let firstAfter := if isLoad then first else if isByte then
      let byteShift : BVExpr 8 := .append (.un .not low) (.const (0 : BitVec 3)) rfl
      let positioned := BVExpr.shiftLeft (zeroExtend (.extract 0 8 value) 248) byteShift
      let mask := BVExpr.shiftLeft (.const 255) byteShift
      .bin first .xor (.bin (.bin first .xor positioned) .and mask)
    else
      let mask := BVExpr.shiftRight (.const (~~~(0 : BitVec 256))) shift
      .bin first .xor (.bin (.bin first .xor (.shiftRight value shift)) .and mask)
  let secondAfter := if isLoad || isByte then second else
    let mask := BVExpr.shiftLeft (.const (~~~(0 : BitVec 256))) opposite
    .bin second .xor (.bin (.bin second .xor (.shiftLeft value opposite)) .and mask)
  let index : BVExpr 64 := zeroExtend (.extract 5 21 offset) 43
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    (if isLoad then stackHeight else scalarSubtract stackHeight (scalarConstant 2)),
    scalarSubtract stackHeight (scalarConstant 1), scalarSubtract stackHeight (scalarConstant 2),
    index, add64 index (scalarConstant 1),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),
    gated stackActive (scalarSubtract remainingGas (scalarConstant 3)), zeroExtend stackActive 63,
    zeroExtend performed 63, zeroExtend secondActive 63, zeroExtend active 63, fetched] ++
    wordLimbs firstAfter ++ wordLimbs secondAfter ++ wordLimbs (if isLoad then loaded else offset)
  let guards := [
    carry (scalarInput 3), borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry (scalarInput 4)),
    gated stackActive (timestampGuard (scalarInput 13) (scalarInput 3)),
    gated performed (timestampGuard (scalarInput 15) (scalarInput 3)),
    gated active (timestampGuard (scalarInput 17) (scalarInput 3)),
    zeroExtend (.bin performed .and (opcodeDefined fetched)) 63] ++
    (if isLoad then [] else [gated performed
      (timestampGuard (scalarInput 14) (scalarInput 3))]) ++
    (if isByte then [] else [gated secondActive
      (timestampGuard (scalarInput 16) (scalarInput 3))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,256,256,256,
    64,64,64,64,64,64,64,64,64,64] expr
  let choose := fun selector yes no => PortWord.select selector yes no
  let offsetWords := laneInputs 12 4
  let firstWords := laneInputs 20 4
  let codeWords := laneInputs 8 4
  let mut receives := #[
    control (constantWord opcode.byte) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 34),
    memory 3 (inputWord 1) (outputWord 3) (inputWord 28) offsetWords,
    memory 0 (inputWord 1) (outputWord 5) (inputWord 30) firstWords,
    memory 5 (inputWord 2) (outputWord 7) (inputWord 32) codeWords]
  let mut sends := #[
    control (constantWord 65536) (outputWord 0) (choose 10 (outputWord 1) (inputWord 4))
      (constantWord 0) (choose 10 (outputWord 2) (inputWord 6))
      (choose 10 (inputWord 36) (inputWord 34)),
    memory 3 (inputWord 1) (outputWord 3) (choose 9 (inputWord 3) (inputWord 28))
      (chooseWords 10 (laneOutputs 22 4) offsetWords),
    memory 0 (inputWord 1) (outputWord 5) (choose 10 (inputWord 3) (inputWord 30))
      (chooseWords 10 (laneOutputs 14 4) firstWords),
    memory 5 (inputWord 2) (outputWord 7) (choose 12 (inputWord 3) (inputWord 32)) codeWords]
  if !isLoad then
    let previous := laneInputs 16 4
    receives := receives.push (memory 3 (inputWord 1) (outputWord 4) (inputWord 29) previous)
    sends := sends.push (memory 3 (inputWord 1) (outputWord 4)
      (choose 10 (inputWord 3) (inputWord 29)) previous)
  if !isByte then
    let previous := laneInputs 24 4
    receives := receives.push (memory 0 (inputWord 1) (outputWord 6) (inputWord 31) previous)
    sends := sends.push (memory 0 (inputWord 1) (outputWord 6)
      (choose 11 (inputWord 3) (inputWord 31)) (chooseWords 11 (laneOutputs 18 4) previous))
  return {
    name := opcodeComponentName opcode.byte "pessimistic"
    circuit
    zeroInputs := opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends
    calls := #[{
      callee := "memory_quote"
      arguments := #[outputWord 8,inputWord 34] ++ laneInputs 12 4 ++
        #[constantWord (if isByte then 1 else 32),constantWord 0,constantWord 0,constantWord 0]
      results := #[inputWord 35,inputWord 36,inputWord 37] }] }

/-- Halt status 0 means success and 2 means exceptional failure.
The final three fields describe an empty return-data slice. The frame
manager must consume this tuple and perform commit or rollback. -/
def frameHalt (clock status gas : PortWord) : Array PortWord :=
  #[constantWord 16,inputWord 0,inputWord 1,clock,status,gas,
    constantWord 0,constantWord 0,constantWord 0]

def haltWorker (fault : Bool) : Except String NamedCircuit := do
  return {
    name := if fault then "shared_fault" else "opcode_STOP_0x00_variant_1"
    circuit := ← lower (Array.replicate 9 64) (scalarInput 3)
    receives := #[control (constantWord (if fault then 65536 else 0))
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 8)]
    sends := #[frameHalt (inputWord 3) (constantWord (if fault then 2 else 0))
      (if fault then constantWord 0 else inputWord 5)] }

def faultComponents : Except String (Array NamedCircuit) := do
  let mut result ← memoryOpcodeComponents
  for opcode in [0x01,0x03,0x0b,0x10,0x11,0x12,0x13,0x14,0x15,0x16,0x17,0x18,
    0x19,0x1a,0x1b,0x1c,0x1d,0x1e] do
    result := result.push (← arithmeticPessimistic opcode)
  for opcode in [MemoryOpcode.load, .store, .storeByte] do
    result := result.push (← memoryPessimistic opcode)
  result := result.push (← haltWorker false)
  result := result.push (← haltWorker true)
  return result

end ZkEvm.Circuit
