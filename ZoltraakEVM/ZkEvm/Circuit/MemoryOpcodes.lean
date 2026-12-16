import ZkEvm.Circuit.Words

/-! Successful MLOAD, MSTORE and MSTORE8 with inline RAM and stack ports.
Aligned word operations have one RAM interaction. Unaligned word
operations have two. Growth calls the exact immediate-charge helper.
There is no RAM read/write service component. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive MemoryOpcode where
  | load | store | storeByte
  deriving DecidableEq

def MemoryOpcode.byte : MemoryOpcode → Nat
  | .load => 0x51 | .store => 0x52 | .storeByte => 0x53

inductive MemoryGrowth where
  | within | one | general
  deriving DecidableEq

/-- Rotate one EVM word right by a checked byte offset. Each of the five
stages selects between the current wiring and a fixed rotation. MSTORE
shares this result between its two complementary destination masks. -/
def memoryWordRotateRight (value : BVExpr 256) (byteOffset : BVExpr 5) : BVExpr 256 :=
  (List.range 5).foldl (fun current stage =>
    let rotated := BVExpr.un (.rotateRight (8 * 2 ^ stage)) current
    .bin current .xor (.bin (.bin current .xor rotated) .and
      (.replicate 256 (.extract stage 1 byteOffset) rfl))) value

/-- Variables 0–7 are control. Variables 8–12 are the instruction,
stack offset, stack value and two RAM words. Variables 13–18 are five
old timestamps and an unused former dispatch slot. Variable 19 is the hot memory word
count, and variable 20 is the expected post-growth gas. -/
def memoryOpcode (opcode : MemoryOpcode) (unaligned : Bool) (growth : MemoryGrowth) :
    Except String NamedCircuit := do
  let isLoad := opcode == .load
  let isByte := opcode == .storeByte
  let splitWords := unaligned && !isByte
  let grows := growth != .within
  let size := if isByte then 1 else 32
  let growthTag := match growth with | .within => 0 | .one => 1 | .general => 2
  let variant := if isByte then 1 + growthTag
    else 1 + (if unaligned then 1 else 0) + 2 * growthTag
  let offset : BVExpr 256 := .var 9
  let value : BVExpr 256 := .var 10
  let first : BVExpr 256 := .var 11
  let second : BVExpr 256 := .var 12
  let low : BVExpr 5 := .extract 0 5 offset
  let shift : BVExpr 8 := .append low (.const (0 : BitVec 3)) rfl
  let loaded := if splitWords then copyWordWindow first second low else first
  let rotated := memoryWordRotateRight value low
  let storeMask := BVExpr.shiftRight (.const (~~~(0 : BitVec 256))) shift
  let firstAfter := if isLoad then first else if isByte then
      let byteShift : BVExpr 8 := .append (.un .not low) (.const (0 : BitVec 3)) rfl
      let positioned := BVExpr.shiftLeft (zeroExtend (.extract 0 8 value) 248) byteShift
      let mask := BVExpr.shiftLeft (.const 255) byteShift
      .bin first .xor (.bin (.bin first .xor positioned) .and mask)
    else if splitWords then
      .bin first .xor (.bin (.bin first .xor rotated) .and storeMask)
    else value
  let secondAfter := if isLoad || !splitWords then second else
    .bin second .xor (.bin (.bin second .xor rotated) .and (.un .not storeMask))
  let stackAfter := if isLoad then loaded else offset
  let rangeEnd : BVExpr 28 := .bin (zeroExtend (.extract 0 26 offset) 2)
    .add (.const (.ofNat 28 (size + 31)))
  let required : BVExpr 23 := .extract 5 23 rangeEnd
  let words := if grows then zeroExtend required 41 else scalarInput 19
  let baseGas := scalarSubtract remainingGas (scalarConstant 3)
  let active := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let index : BVExpr 64 := zeroExtend (.extract 5 21 offset) 43
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    (if isLoad then stackHeight else scalarSubtract stackHeight (scalarConstant 2)),
    scalarSubtract stackHeight (scalarConstant 1), baseGas, words,
    index, add64 index (scalarConstant 1),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)), fetched, zeroExtend active 63] ++
    wordLimbs firstAfter ++ wordLimbs secondAfter ++ wordLimbs stackAfter ++
    [scalarSubtract stackHeight (scalarConstant 2)]
  let mut guards := [
    borrow remainingGas (scalarConstant 3),
    borrow stackHeight (scalarConstant (if isLoad then 1 else 2)),
    borrow (scalarConstant 1024) stackHeight,
    carry (scalarInput 3), carry (scalarInput 4), borrow (scalarInput 3) (scalarConstant 1),
    timestampGuard (scalarInput 13) (scalarInput 3),
    timestampGuard (scalarInput 15) (scalarInput 3),
    gated active (timestampGuard (scalarInput 17) (scalarInput 3))]
  if !isLoad then guards := guards ++ [timestampGuard (scalarInput 14) (scalarInput 3)]
  if splitWords then
    let nonzero : BVExpr 1 := anyBit low
    guards := guards ++ [zeroExtend (.un .not nonzero) 63,
      timestampGuard (scalarInput 16) (scalarInput 3)]
  if !grows then
    let old : BVExpr 23 := zeroExtend (.extract 0 21 (scalarInput 19)) 2
    guards := guards ++ [zeroExtend
      (.extract 23 1 (sub (zeroExtend old 1) (zeroExtend required 1))) 63]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let widths := #[64,64,64,64,64,64,64,64,256,256,256,256,256,
    64,64,64,64,64,64,64,64]
  let circuit ← lower widths expr
  let mut zeroInputs := if growth == .general then #[] else
    (Array.range 230).map (· + 12 * 64 + 26)
  if !grows then zeroInputs := zeroInputs ++ (Array.range 43).map (· + 34 * 64 + 21)
  if !isByte && !unaligned then zeroInputs := zeroInputs ++ (Array.range 5).map (· + 12 * 64)
  let gas := if grows then inputWord 35 else outputWord 4
  let mut receives := #[
    control (constantWord opcode.byte) (inputWord 3) (inputWord 4)
      (inputWord 5) (inputWord 6) (inputWord 34),
    memory 3 (inputWord 1) (outputWord 3) (inputWord 28) (laneInputs 12 4),
    memory 0 (inputWord 1) (outputWord 6) (inputWord 30) (laneInputs 20 4),
    memory 5 (inputWord 2) (outputWord 8) (inputWord 32) (laneInputs 8 4)]
  let mut sends := #[
    control (outputWord 9) (outputWord 0) (outputWord 1) gas (outputWord 2) (outputWord 5),
    memory 3 (inputWord 1) (outputWord 3) (inputWord 3) (laneOutputs 19 4),
    memory 0 (inputWord 1) (outputWord 6) (inputWord 3) (laneOutputs 11 4),
    memory 5 (inputWord 2) (outputWord 8) (.select 10 (inputWord 3) (inputWord 32)) (laneInputs 8 4)]
  if !isLoad then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 23) (inputWord 29) (laneInputs 16 4))
    sends := sends.push (memory 3 (inputWord 1) (outputWord 23) (inputWord 3) (laneInputs 16 4))
  if splitWords then
    receives := receives.push (memory 0 (inputWord 1) (outputWord 7) (inputWord 31) (laneInputs 24 4))
    sends := sends.push (memory 0 (inputWord 1) (outputWord 7) (inputWord 3) (laneOutputs 15 4))
  let calls := if grows then #[{
    callee := if growth == .one then "memory_grow_one"
      else "memory_grow"
    arguments := if growth == .one then #[outputWord 4,inputWord 34,outputWord 5]
      else #[outputWord 4,inputWord 34] ++ laneInputs 12 4 ++
        #[constantWord size,constantWord 0,constantWord 0,constantWord 0]
    results := #[inputWord 35,outputWord 5] : CircuitCall }] else #[]
  return {
    name := opcodeComponentName opcode.byte s!"variant_{variant}"
    circuit
    zeroInputs := zeroInputs ++ opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    sends
    receives
    calls }

def memoryOpcodeComponents : Except String (Array NamedCircuit) := do
  let mut result ← wordComponents
  for opcode in [MemoryOpcode.load, .store] do
    for unaligned in [false,true] do
      for growth in [MemoryGrowth.within, .one, .general] do
        result := result.push (← memoryOpcode opcode unaligned growth)
  for growth in [MemoryGrowth.within, .one, .general] do
    result := result.push (← memoryOpcode .storeByte false growth)
  return result

end ZkEvm.Circuit
