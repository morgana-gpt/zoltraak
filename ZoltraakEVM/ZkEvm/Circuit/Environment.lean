import ZkEvm.Circuit.Jump

/-! Context and environment reads use inline memory histories. The
frame manager initializes cold frame fields. The entry initializes
global fields and the read-only block/blob hash histories. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def byteMember (byte : BVExpr 8) (allowed : List Nat) : BVExpr 1 :=
  let mask : BitVec 256 := .ofNat 256 (allowed.foldl (fun bits value => bits + 2^value) 0)
  .extract 0 1 (.shiftRight (.const mask) byte)

/-- A fixed set of fifteen two-gas getters shares this worker. Inputs
match stackRearrange, replacing its two stack words with the old stack
destination and the authenticated field value. -/
def environmentGetter (pessimistic : Bool) : Except String NamedCircuit := do
  let label := scalarInput 16
  let opcode : BVExpr 8 := .extract 0 8 label
  let allowed := byteMember opcode [0x30,0x32,0x33,0x34,0x36,0x3a,0x3d,
    0x41,0x42,0x43,0x44,0x45,0x46,0x48,0x4a]
  let frameField := byteMember opcode [0x30,0x33,0x34,0x36,0x3d]
  let space := scalarChoice frameField (scalarConstant 4) (scalarConstant 6)
  let owner := scalarChoice frameField (scalarInput 1) (scalarInput 0)
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow (scalarInput 5) (scalarConstant 2)) .or
      (borrow (scalarConstant 1023) (scalarInput 6))
  let performed : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let active := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    sub (scalarInput 5) (scalarConstant 2),add64 (scalarInput 6) (scalarConstant 1),
    scalarInput 6,.shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend performed 63,zeroExtend active 63,space,owner,zeroExtend opcode 56]
  let guards := [
    .bin label .xor (add64 (zeroExtend opcode 56) (scalarConstant (if pessimistic then 0 else 256))),
    zeroExtend (.un .not allowed) 63,
    carry (scalarInput 3),borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry (scalarInput 4)),
    gated performed (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 11)),
    gated performed (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 12)),
    gated active (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 13))] ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
      else [zeroExtend failed 63,
        .bin fetched .xor (.bin (scalarInput 14) .and (scalarConstant 255)),
        .shiftRight (scalarInput 14) (.const (16 : BitVec 8))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,256,64,64,64,64,64,64] expr
  let old := laneInputs 12 4
  let field := laneInputs 16 4
  let code := laneInputs 8 4
  let choose := fun yes no => PortWord.select 7 yes no
  return {
    name := s!"opcode_family_environment_{if pessimistic then "pessimistic" else "variant_1"}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      control (inputWord 25) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 4) (inputWord 20) old,
      copyMemory (outputWord 9) (outputWord 10) (outputWord 11) (inputWord 21) field,
      memory 5 (inputWord 2) (outputWord 5) (inputWord 22) code]
    sends := #[
      control (if pessimistic then constantWord 65536 else inputWord 23)
        (outputWord 0) (choose (outputWord 1) (inputWord 4))
        (if pessimistic then constantWord 0 else outputWord 2)
        (choose (outputWord 3) (inputWord 6)) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 4) (choose (inputWord 3) (inputWord 20))
        (chooseWords 7 field old),
      copyMemory (outputWord 9) (outputWord 10) (outputWord 11)
        (choose (inputWord 3) (inputWord 21)) field,
      memory 5 (inputWord 2) (outputWord 5) (.select 8 (inputWord 3) (inputWord 22)) code] }

/-- BLOCKHASH uses a full-width difference in [1,256]. BLOBHASH uses
an unsigned full-width index/length comparison. Invalid indices return
zero and cancel the unused history-record pair. -/
def indexedEnvironment (blockHash pessimistic : Bool) : Except String NamedCircuit := do
  let opcode := if blockHash then 0x40 else 0x49
  let cost := if blockHash then 20 else 3
  let index : BVExpr 256 := .var 9
  let limit : BVExpr 256 := .var 10
  let valid := if blockHash then
      let difference : BVExpr 257 := sub (zeroExtend limit 1) (zeroExtend index 1)
      let low : BVExpr 9 := .extract 0 9 difference
      let tooLarge : BVExpr 1 := .extract 9 1 (sub (.const (256 : BitVec 10)) (zeroExtend low 1))
      .bin (.bin (.un .not (nonzeroBits (.extract 9 248 difference))) .and (nonzeroBits low))
        .and (.un .not tooLarge)
    else .extract 0 1 (wordLess index limit)
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow (scalarInput 5) (scalarConstant cost)) .or
      (.bin (borrow (scalarInput 6) (scalarConstant 1)) .or
        (borrow (scalarConstant 1024) (scalarInput 6)))
  let performed : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let historyActive := BVExpr.bin performed .and valid
  let active := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let result := wordChoice valid (.var 11) (.const 0)
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    sub (scalarInput 5) (scalarConstant cost),sub (scalarInput 6) (scalarConstant 1),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend performed 63,zeroExtend historyActive 63,zeroExtend active 63] ++ wordLimbs result
  let guards := [
    carry (scalarInput 3),borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry (scalarInput 4)),
    gated performed (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 12)),
    gated performed (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 13)),
    gated historyActive (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 14)),
    gated active (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 15))] ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
      else [zeroExtend failed 63,
        .bin fetched .xor (.bin (scalarInput 16) .and (scalarConstant 255)),
        .shiftRight (scalarInput 16) (.const (16 : BitVec 8))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,256,256,64,64,64,64,64,64] expr
  let old := laneInputs 12 4
  let current := laneInputs 16 4
  let history := laneInputs 20 4
  let code := laneInputs 8 4
  let choose := fun selector yes no => PortWord.select selector yes no
  let record := fun timestamp => kvPort (constantWord (if blockHash then 18 else 19))
    #[constantWord 0,constantWord 0,constantWord 0] (inputWord 0) old timestamp history
  let field := constantWord (if blockHash then 0x43 else 0x49)
  return {
    name := s!"opcode_{opcode}_{if pessimistic then "pessimistic" else "variant_1"}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      control (constantWord ((if pessimistic then 0 else 256) + opcode))
        (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 29),
      memory 3 (inputWord 1) (outputWord 3) (inputWord 24) old,
      memory 6 (inputWord 0) field (inputWord 25) current,
      record (inputWord 26),
      memory 5 (inputWord 2) (outputWord 4) (inputWord 27) code]
    sends := #[
      control (if pessimistic then constantWord 65536 else inputWord 28)
        (outputWord 0) (choose 6 (outputWord 1) (inputWord 4))
        (if pessimistic then constantWord 0 else outputWord 2) (inputWord 6) (inputWord 29),
      memory 3 (inputWord 1) (outputWord 3) (choose 6 (inputWord 3) (inputWord 24))
        (chooseWords 6 (laneOutputs 9 4) old),
      memory 6 (inputWord 0) field (choose 6 (inputWord 3) (inputWord 25)) current,
      record (choose 7 (inputWord 3) (inputWord 26)),
      memory 5 (inputWord 2) (outputWord 4) (choose 8 (inputWord 3) (inputWord 27)) code] }

def environmentComponents : Except String (Array NamedCircuit) := do
  let mut result ← jumpComponents
  for pessimistic in [false,true] do result := result.push (← environmentGetter pessimistic)
  for blockHash in [false,true] do
    for pessimistic in [false,true] do result := result.push (← indexedEnvironment blockHash pessimistic)
  return result

end ZkEvm.Circuit
