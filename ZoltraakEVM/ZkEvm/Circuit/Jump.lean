import ZkEvm.Circuit.Push

/-! JUMP and JUMPI validate a taken destination by one indexed read
of the precomputed jump-destination table. There is no bytecode scan.
A zero JUMPI condition uses an ordinary sequential raw-code fetch. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def jumpOpcode (conditional pessimistic : Bool) : Except String NamedCircuit := do
  let opcode := if conditional then 0x57 else 0x56
  let cost := if conditional then 10 else 8
  let consumed := if conditional then 2 else 1
  let destination : BVExpr 256 := .var 9
  let taken : BVExpr 1 := if conditional then wordNonzero (.var 10) else .const 1
  let low : BVExpr 64 := .extract 0 64 destination
  let bounds := BVExpr.bin (.un .not (nonzeroBits (.extract 64 192 destination))) .and
    (.extract 0 1 (borrow low (scalarInput 7)))
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow (scalarInput 5) (scalarConstant cost)) .or
      (.bin (borrow (scalarInput 6) (scalarConstant consumed)) .or
        (borrow (scalarConstant 1024) (scalarInput 6)))
  let baseActive : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let queryPC := scalarChoice taken low (scalarInput 4)
  let active := BVExpr.bin baseActive .and
    (.bin (.bin taken .and bounds) .or
      (.bin (.un .not taken) .and (codeActive (scalarInput 4) (scalarInput 7))))
  let jumpdest : BVExpr 1 := .extract 0 1 (.shiftRight
    (.extract 0 32 (.var 8 : BVExpr 256)) (.extract 0 5 queryPC))
  let targetValid := BVExpr.bin bounds .and jumpdest
  let performed : BVExpr 1 := if pessimistic then
    .bin baseActive .and (.bin (.un .not taken) .or targetValid) else .const 1
  let byte := scalarChoice taken (scalarConstant 0x5b) (instructionByte (.var 8) queryPC)
  let fetched := gated active byte
  let space := scalarChoice taken (scalarConstant 1) (scalarConstant 5)
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 queryPC (scalarConstant 1),
    sub (scalarInput 5) (scalarConstant cost),sub (scalarInput 6) (scalarConstant consumed),
    sub (scalarInput 6) (scalarConstant 1),sub (scalarInput 6) (scalarConstant 2),
    .shiftRight queryPC (.const (5 : BitVec 8)),fetched,zeroExtend baseActive 63,
    zeroExtend active 63,zeroExtend performed 63,space,zeroExtend taken 63]
  let guards := [
    carry (scalarInput 3),borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry queryPC),
    gated baseActive (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 11)),
    gated active (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 13))] ++
    (if conditional then [gated baseActive
      (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 12))] else []) ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
      else [zeroExtend failed 63,zeroExtend (.bin taken .and (.un .not targetValid)) 63,
        .bin fetched .xor (.bin (scalarInput 14) .and (scalarConstant 255)),
        .shiftRight (scalarInput 14) (.const (16 : BitVec 8))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,256,64,64,64,64,64] expr
  let choose := fun selector yes no => PortWord.select selector yes no
  -- A conditional jump already needs the raw-code columns for its
  -- fallthrough case. The bitmap history authenticates their zero high
  -- limbs on a taken branch, so no per-limb selector is necessary.
  let code := if conditional then laneInputs 8 4 else
    #[inputWord 8,constantWord 0,constantWord 0,constantWord 0]
  let top := laneInputs 12 4
  let mut receives := #[
    control (constantWord ((if pessimistic then 0 else 256) + opcode))
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 24),
    memory 3 (inputWord 1) (outputWord 4) (inputWord 20) top,
    copyMemory (outputWord 11) (inputWord 2) (outputWord 6) (inputWord 22) code]
  let mut sends := #[
    control (if pessimistic then constantWord 65536 else inputWord 23)
      (outputWord 0) (choose 10 (outputWord 1) (inputWord 4))
      (if pessimistic then constantWord 0 else outputWord 2)
      (choose 10 (outputWord 3) (inputWord 6)) (inputWord 24),
    memory 3 (inputWord 1) (outputWord 4) (choose 8 (inputWord 3) (inputWord 20)) top,
    copyMemory (outputWord 11) (inputWord 2) (outputWord 6)
      (choose 9 (inputWord 3) (inputWord 22)) code]
  if conditional then
    let condition := laneInputs 16 4
    receives := receives.push (memory 3 (inputWord 1) (outputWord 5) (inputWord 21) condition)
    sends := sends.push (memory 3 (inputWord 1) (outputWord 5)
      (choose 8 (inputWord 3) (inputWord 21)) condition)
  return {
    name := s!"opcode_{opcode}_{if pessimistic then "pessimistic" else "variant_1"}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def jumpComponents : Except String (Array NamedCircuit) := do
  let mut result ← pushComponents
  for conditional in [false,true] do
    for pessimistic in [false,true] do result := result.push (← jumpOpcode conditional pessimistic)
  return result

end ZkEvm.Circuit
