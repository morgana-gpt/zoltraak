import ZkEvm.Circuit.Push
import ZkEvm.Circuit.Scalar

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
  let taken : BVExpr 1 := if conditional then anyBit (.var 10 : BVExpr 256) else .const 1
  let low : BVExpr 64 := .extract 0 64 destination
  let bounds := BVExpr.bin (.un .not (anyBit (.extract 64 192 destination))) .and
    (scalarLess low (scalarInput 7))
  let charged := subtractLowBits 64 remainingGas (scalarConstant cost)
  let heightAfter := subtractLowBits 11 stackHeight (scalarConstant consumed)
  let heightExceeded := (subtractLowBits 11 (scalarConstant 1024) stackHeight).2
  let failed : BVExpr 1 := .bin charged.2 .or (.bin heightAfter.2 .or heightExceeded)
  let baseActive : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let queryPC := scalarChoice taken low (scalarInput 4)
  let active : BVExpr 1 := if !conditional && !pessimistic then .const 1 else
    .bin baseActive .and (.bin (.bin taken .and bounds) .or
      (.bin (.un .not taken) .and (scalarLess (scalarInput 4) (scalarInput 7))))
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
    charged.1,heightAfter.1,
    (subtractLowBits 11 stackHeight (scalarConstant 1)).1,
    (subtractLowBits 11 stackHeight (scalarConstant 2)).1,
    .shiftRight queryPC (.const (5 : BitVec 8)),fetched,zeroExtend baseActive 63,
    zeroExtend active 63,zeroExtend performed 63,space,zeroExtend taken 63]
  let guards := [
    carry (scalarInput 3),
    (if pessimistic then zeroExtend (.un .not (anyBit (scalarInput 3))) 63 else .const 0),
    gated performed (carry queryPC),
    zeroExtend (.bin baseActive .and (.un .not (scalarLess (scalarInput 11) (scalarInput 3)))) 63,
    zeroExtend (.bin active .and (.un .not (scalarLess (scalarInput 13) (scalarInput 3)))) 63] ++
    (if conditional then [zeroExtend (.bin baseActive .and
      (.un .not (scalarLess (scalarInput 12) (scalarInput 3)))) 63] else []) ++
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
    zeroInputs := opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def jumpComponents : Except String (Array NamedCircuit) := do
  let mut result ← pushComponents
  for conditional in [false,true] do
    for pessimistic in [false,true] do result := result.push (← jumpOpcode conditional pessimistic)
  return result

end ZkEvm.Circuit
