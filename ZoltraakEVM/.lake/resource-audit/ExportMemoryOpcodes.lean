import ZkEvm.Circuit.MemoryOpcodes
open ZkEvm.Circuit Std.Tactic.BVDecide
set_option maxRecDepth 100000
set_option maxHeartbeats 10000000

def memoryOpcodeFixed (fixedOffset : Fin 32) (opcode : MemoryOpcode) (unaligned : Bool) (growth : MemoryGrowth) :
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
  let low : BVExpr 5 := .const (.ofNat 5 fixedOffset.val)
  let shift : BVExpr 8 := .append low (.const (0 : BitVec 3)) rfl
  let opposite := sub (.const (0 : BitVec 8)) shift
  let loaded := if splitWords then BVExpr.bin (.shiftLeft first shift) .or (.shiftRight second opposite)
    else first
  let firstAfter := if isLoad then first else if isByte then
      let byteShift : BVExpr 8 := .append (.un .not low) (.const (0 : BitVec 3)) rfl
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
  let mut guards := [zeroExtend (.bin (.extract 0 5 offset) .xor low) 59,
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
    name := opcodeComponentName opcode.byte s!"offset_{fixedOffset.val}_growth_{growthTag}"
    circuit
    zeroInputs := zeroInputs ++ opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    sends
    receives
    calls }

def memoryOpcodeWindow (opcode : MemoryOpcode) (unaligned : Bool) (growth : MemoryGrowth) :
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
  let loaded := if splitWords then
      .extract 256 256 (.shiftLeft (.append first second rfl : BVExpr 512) shift)
    else first
  let rotated : BVExpr 256 := (List.range 5).foldl (fun current index =>
    let other := BVExpr.un (.rotateRight (8 * 2 ^ index)) current
    .bin current .xor (.bin (.bin current .xor other) .and
      (.replicate 256 (.extract index 1 low) rfl))) value
  let firstAfter := if isLoad then first else if isByte then
      let byteShift : BVExpr 8 := .append (.un .not low) (.const (0 : BitVec 3)) rfl
      let positioned := BVExpr.shiftLeft (zeroExtend (.extract 0 8 value) 248) byteShift
      let mask := BVExpr.shiftLeft (.const 255) byteShift
      .bin first .xor (.bin (.bin first .xor positioned) .and mask)
    else if splitWords then
      let mask := BVExpr.shiftRight (.const (~~~(0 : BitVec 256))) shift
      .bin first .xor (.bin (.bin first .xor rotated) .and mask)
    else value
  let secondAfter := if isLoad || !splitWords then second else
    let mask := BVExpr.un .not (.shiftRight (.const (~~~(0 : BitVec 256))) shift)
    .bin second .xor (.bin (.bin second .xor rotated) .and mask)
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
    name := opcodeComponentName opcode.byte s!"window_variant_{variant}"
    circuit
    zeroInputs := zeroInputs ++ opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    sends
    receives
    calls }

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let defs ← match (do
    let mut result := #[← memoryGrow,← memoryGrowOne]
    for opcode in [MemoryOpcode.load, .store] do
      for growth in [MemoryGrowth.within, .one, .general] do
        result := result.push (← memoryOpcode opcode false growth)
        result := result.push (← memoryOpcode opcode true growth)
        result := result.push (← memoryOpcodeWindow opcode true growth)
        for offset in ([⟨1,by decide⟩,⟨16,by decide⟩,⟨31,by decide⟩] : List (Fin 32)) do
          result := result.push (← memoryOpcodeFixed offset opcode true growth)
    pure result : Except String (Array NamedCircuit)) with
    | .ok defs => pure defs
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson defs).compress ++ "\n")
