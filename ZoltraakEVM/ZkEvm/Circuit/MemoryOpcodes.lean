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

/-- Variables 0–7 are control. Variables 8–12 are the instruction,
stack offset, stack value and two RAM words. Variables 13–18 are five
old timestamps and next dispatch. Variable 19 is the hot memory word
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
  let opposite := sub (.const (0 : BitVec 8)) shift
  let loaded := if splitWords then BVExpr.bin (.shiftLeft first shift) .or (.shiftRight second opposite)
    else first
  let firstAfter := if isLoad then first else if isByte then
      let byteShift : BVExpr 8 := .append (sub (.const 31) low) (.const (0 : BitVec 3)) rfl
      let positioned := BVExpr.shiftLeft (zeroExtend (.extract 0 8 value) 248) byteShift
      let mask := BVExpr.shiftLeft (.const 255) byteShift
      .bin first .xor (.bin (.bin first .xor positioned) .and mask)
    else if splitWords then
      let mask := BVExpr.shiftRight (.const (~~~(0 : BitVec 256))) shift
      .bin first .xor (.bin (.bin first .xor (.shiftRight value shift)) .and mask)
    else value
  let secondAfter := if isLoad || !splitWords then second else
    let mask := BVExpr.shiftLeft (.const (~~~(0 : BitVec 256))) opposite
    .bin second .xor (.bin (.bin second .xor (.shiftLeft value opposite)) .and mask)
  let stackAfter := if isLoad then loaded else offset
  let rangeEnd : BVExpr 44 := .bin (zeroExtend (.extract 0 42 offset) 2)
    .add (.const (.ofNat 44 (size + 31)))
  let required : BVExpr 39 := .extract 5 39 rangeEnd
  let words := if grows then zeroExtend required 25 else scalarInput 19
  let baseGas := sub (scalarInput 5) (scalarConstant 3)
  let active := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let index : BVExpr 64 := zeroExtend (.extract 5 37 offset) 27
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    (if isLoad then scalarInput 6 else sub (scalarInput 6) (scalarConstant 2)),
    sub (scalarInput 6) (scalarConstant 1), baseGas, words,
    index, add64 index (scalarConstant 1),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)), fetched, zeroExtend active 63] ++
    wordLimbs firstAfter ++ wordLimbs secondAfter ++ wordLimbs stackAfter ++
    [sub (scalarInput 6) (scalarConstant 2)]
  let mut guards := [
    borrow (scalarInput 5) (scalarConstant 3),
    borrow (scalarInput 6) (scalarConstant (if isLoad then 1 else 2)),
    borrow (scalarConstant 1024) (scalarInput 6),
    carry (scalarInput 3), carry (scalarInput 4), borrow (scalarInput 3) (scalarConstant 1),
    borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 13),
    borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 15),
    gated active (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 17)),
    .bin fetched .xor (.bin (scalarInput 18) .and (scalarConstant 255)),
    .shiftRight (scalarInput 18) (.const (16 : BitVec 8))]
  if !isLoad then guards := guards ++ [borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 14)]
  if splitWords then
    let nonzero : BVExpr 1 := .extract 4 1 (.bin low .or (sub (.const 0) low))
    guards := guards ++ [zeroExtend (.un .not nonzero) 63,
      borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 16)]
  if !grows then
    let old : BVExpr 39 := zeroExtend (.extract 0 37 (scalarInput 19)) 2
    guards := guards ++ [zeroExtend
      (.extract 39 1 (sub (zeroExtend old 1) (zeroExtend required 1))) 63]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let widths := #[64,64,64,64,64,64,64,64,256,256,256,256,256,
    64,64,64,64,64,64,64,64]
  let circuit ← lower widths expr
  let mut zeroInputs := if growth == .general then #[] else
    (Array.range 214).map (· + 12 * 64 + 42)
  if !grows then zeroInputs := zeroInputs ++ (Array.range 27).map (· + 34 * 64 + 37)
  if !isByte && !unaligned then zeroInputs := zeroInputs ++ (Array.range 5).map (· + 12 * 64)
  let gas := if grows then inputWord 35 else outputWord 4
  let mut receives := #[
    control (constantWord (256 * variant + opcode.byte)) (inputWord 3) (inputWord 4)
      (inputWord 5) (inputWord 6) (inputWord 34),
    memory 3 (inputWord 1) (outputWord 3) (inputWord 28) (laneInputs 12 4),
    memory 0 (inputWord 1) (outputWord 6) (inputWord 30) (laneInputs 20 4),
    memory 5 (inputWord 2) (outputWord 8) (inputWord 32) (laneInputs 8 4)]
  let mut sends := #[
    control (inputWord 33) (outputWord 0) (outputWord 1) gas (outputWord 2) (outputWord 5),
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
    callee := if growth == .one then "memory_grow_one" else "memory_grow"
    arguments := if growth == .one then #[outputWord 4,inputWord 34,outputWord 5]
      else #[outputWord 4,inputWord 34] ++ laneInputs 12 4 ++
        #[constantWord size,constantWord 0,constantWord 0,constantWord 0]
    results := #[inputWord 35,outputWord 5] : CircuitCall }] else #[]
  return {
    name := s!"opcode_{opcode.byte}_variant_{variant}"
    circuit
    zeroInputs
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
