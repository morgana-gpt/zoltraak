import ZkEvm.Circuit.Fault

/-! DUP and SWAP have a checked depth parameter. Each family has one
normal worker and one pessimistic worker. The source dispatch label
still contains the literal opcode byte authenticated by its predecessor.
There is no opcode interpreter or stack read/write service component. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def scalarChoice (condition : BVExpr 1) (yes no : BVExpr 64) : BVExpr 64 :=
  .bin no .xor (gated condition (.bin yes .xor no))

/-- Variables 0–7 are execution control, 8 the raw instruction word,
9–10 the two old stack words, 11–13 old timestamps, 14 the next
dispatch, 15 the memory word count and 16 the source dispatch. -/
def stackRearrange (swap pessimistic : Bool) : Except String NamedCircuit := do
  let label := scalarInput 16
  let index : BVExpr 4 := .extract 0 4 label
  let depth := add64 (zeroExtend index 60) (scalarConstant 1)
  let minimum := if swap then add64 depth (scalarConstant 1) else depth
  let maximum := if swap then 1024 else 1023
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow remainingGas (scalarConstant 3)) .or
      (.bin (borrow stackHeight minimum) .or (borrow (scalarConstant maximum) stackHeight))
  let performed : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let active := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let firstIndex := if swap then scalarSubtract stackHeight (scalarConstant 1) else scalarSubtract stackHeight depth
  let secondIndex := if swap then scalarSubtract firstIndex depth else stackHeight
  let nextHeight := if swap then stackHeight else add64 stackHeight (scalarConstant 1)
  let first : BVExpr 256 := .var 9
  let second : BVExpr 256 := .var 10
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract remainingGas (scalarConstant 3), nextHeight, firstIndex, secondIndex,
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)), fetched,
    zeroExtend performed 63, zeroExtend active 63] ++
    wordLimbs (if swap then second else first) ++ wordLimbs first
  let base := (if pessimistic then 0 else 256) + (if swap then 0x90 else 0x80)
  let guards := [
    .bin label .xor (.bin (scalarConstant base) .or (zeroExtend index 60)),
    carry (scalarInput 3), borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry (scalarInput 4)),
    gated performed (timestampGuard (scalarInput 11) (scalarInput 3)),
    gated performed (timestampGuard (scalarInput 12) (scalarInput 3)),
    gated active (timestampGuard (scalarInput 13) (scalarInput 3))] ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
      else [zeroExtend failed 63,
        .bin fetched .xor (.bin (scalarInput 14) .and (scalarConstant 255)),
        .shiftRight (scalarInput 14) (.const (16 : BitVec 8))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,256,64,64,64,64,64,64] expr
  let beforeFirst := laneInputs 12 4
  let beforeSecond := laneInputs 16 4
  let choose := fun yes no => PortWord.select 8 yes no
  let firstAfter := if swap then chooseWords 8 (laneOutputs 10 4) beforeFirst else beforeFirst
  let code := laneInputs 8 4
  return {
    name := s!"opcode_family_{if swap then "swap" else "dup"}_{if pessimistic then "pessimistic" else "variant_1"}"
    circuit
    zeroInputs := opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      control (inputWord 25) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 4) (inputWord 20) beforeFirst,
      memory 3 (inputWord 1) (outputWord 5) (inputWord 21) beforeSecond,
      memory 5 (inputWord 2) (outputWord 6) (inputWord 22) code]
    sends := #[
      control (if pessimistic then constantWord 65536 else inputWord 23)
        (outputWord 0) (choose (outputWord 1) (inputWord 4))
        (if pessimistic then constantWord 0 else outputWord 2)
        (choose (outputWord 3) (inputWord 6)) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 4) (choose (inputWord 3) (inputWord 20)) firstAfter,
      memory 3 (inputWord 1) (outputWord 5) (choose (inputWord 3) (inputWord 21))
        (chooseWords 8 (laneOutputs 14 4) beforeSecond),
      memory 5 (inputWord 2) (outputWord 6) (.select 9 (inputWord 3) (inputWord 22)) code] }

inductive LocalStackOpcode where
  | pop | jumpdest | getter
  deriving DecidableEq

/-- Hot getters share one worker for CODESIZE, PC, MSIZE, GAS and
PUSH0. The dynamic source byte is checked against this fixed set. -/
def localStack (kind : LocalStackOpcode) (pessimistic : Bool) : Except String NamedCircuit := do
  let getter := kind == .getter
  let pop := kind == .pop
  let cost := if kind == .jumpdest then 1 else 2
  let sourceByte : BVExpr 8 := if getter then .extract 0 8 (scalarInput 14)
    else .const (.ofNat 8 (if pop then 0x50 else 0x5b))
  let isOpcode := fun byte => BVExpr.un .not (nonzeroBits (.bin sourceByte .xor (.const (.ofNat 8 byte))))
  let allowed := BVExpr.bin (.bin (isOpcode 0x38) .or (isOpcode 0x58)) .or
    (.bin (.bin (isOpcode 0x59) .or (isOpcode 0x5a)) .or (isOpcode 0x5f))
  let codeSize := gated (isOpcode 0x38) (scalarInput 7)
  let pc := gated (isOpcode 0x58) (scalarSubtract (scalarInput 4) (scalarConstant 1))
  let memorySize := gated (isOpcode 0x59) (.shiftLeft (scalarInput 13) (.const (5 : BitVec 8)))
  let gas := gated (isOpcode 0x5a) (scalarSubtract remainingGas (scalarConstant cost))
  let pushed := BVExpr.bin (.bin codeSize .xor pc) .xor (.bin memorySize .xor gas)
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow remainingGas (scalarConstant cost)) .or
      (.bin (borrow stackHeight (scalarConstant (if pop then 1 else 0))) .or
        (borrow (scalarConstant (if getter then 1023 else 1024)) stackHeight))
  let performed : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let active := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let nextHeight := if getter then add64 stackHeight (scalarConstant 1)
    else if pop then scalarSubtract stackHeight (scalarConstant 1) else stackHeight
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1), add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract remainingGas (scalarConstant cost), nextHeight, stackHeight,
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)), fetched,
    zeroExtend active 63,pushed,scalarConstant 0,scalarConstant 0,scalarConstant 0,
    zeroExtend performed 63]
  let guards := [
    carry (scalarInput 3), borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry (scalarInput 4)),
    gated active (timestampGuard (scalarInput 11) (scalarInput 3))] ++
    (if getter then [
      .bin (scalarInput 14) .xor (add64 (zeroExtend sourceByte 56) (scalarConstant (if pessimistic then 0 else 256))),
      zeroExtend (.un .not allowed) 63,
      gated performed (timestampGuard (scalarInput 10) (scalarInput 3)),
      gated (isOpcode 0x58) (borrow (scalarInput 4) (scalarConstant 1))] else []) ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
      else [zeroExtend failed 63,
        .bin fetched .xor (.bin (scalarInput 12) .and (scalarConstant 255)),
        .shiftRight (scalarInput 12) (.const (16 : BitVec 8))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,64,64,64,64,64] expr
  let dispatch := if getter then inputWord 20 else constantWord
    ((if pessimistic then 0 else 256) + (if pop then 0x50 else 0x5b))
  let choose := fun yes no => PortWord.select 12 yes no
  let code := laneInputs 8 4
  let mut receives := #[
    control dispatch (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 19),
    memory 5 (inputWord 2) (outputWord 5) (inputWord 17) code]
  let mut sends := #[
    control (if pessimistic then constantWord 65536 else inputWord 18)
      (outputWord 0) (choose (outputWord 1) (inputWord 4))
      (if pessimistic then constantWord 0 else outputWord 2)
      (choose (outputWord 3) (inputWord 6)) (inputWord 19),
    memory 5 (inputWord 2) (outputWord 5) (.select 7 (inputWord 3) (inputWord 17)) code]
  if getter then
    let old := laneInputs 12 4
    receives := receives.push (memory 3 (inputWord 1) (outputWord 4) (inputWord 16) old)
    sends := sends.push (memory 3 (inputWord 1) (outputWord 4)
      (choose (inputWord 3) (inputWord 16)) (chooseWords 12 (laneOutputs 8 4) old))
  let name := if getter then "family_hot_getter" else if pop then "80" else "91"
  return {
    name := s!"opcode_{name}_{if pessimistic then "pessimistic" else "variant_1"}"
    circuit
    zeroInputs := opcodeScalarBounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def stackComponents : Except String (Array NamedCircuit) := do
  let mut result ← faultComponents
  for swap in [false,true] do
    for pessimistic in [false,true] do result := result.push (← stackRearrange swap pessimistic)
  for kind in [LocalStackOpcode.pop,.jumpdest,.getter] do
    for pessimistic in [false,true] do result := result.push (← localStack kind pessimistic)
  return result

end ZkEvm.Circuit
