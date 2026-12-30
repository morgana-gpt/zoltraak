import ZkEvm.Circuit.Fault
open ZkEvm.Circuit Std.Tactic.BVDecide

def memoryPessimisticBaseline (opcode : MemoryOpcode) : Except String NamedCircuit := do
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
    name := opcodeComponentName opcode.byte "baseline_pessimistic"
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

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let defs ← match (do
    let mut result := #[← memoryQuote]
    for opcode in [MemoryOpcode.load,.store,.storeByte] do
      result := result.push (← memoryPessimisticBaseline opcode)
      result := result.push (← memoryPessimistic opcode)
    pure result : Except String (Array NamedCircuit)) with
    | .ok defs => pure defs
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson defs).compress ++ "\n")
