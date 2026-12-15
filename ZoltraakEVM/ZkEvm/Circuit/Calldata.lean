import ZkEvm.Circuit.Environment

/-! CALLDATALOAD reads an immutable logical slice without copying it.
The frame's cold field 0x100 packs owner, byte base, length and source
namespace. Entry calldata uses namespace 2. A child can use the suspended
parent's RAM in namespace 0. Missing bytes are explicitly zero-padded. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def calldataLoad (pessimistic : Bool) : Except String NamedCircuit := do
  let index : BVExpr 256 := .var 9
  let sliceDescriptor : BVExpr 256 := .var 10
  let owner : BVExpr 64 := .extract 0 64 sliceDescriptor
  let base : BVExpr 64 := .extract 64 64 sliceDescriptor
  let size : BVExpr 64 := .extract 128 64 sliceDescriptor
  let space : BVExpr 64 := .extract 192 64 sliceDescriptor
  let low : BVExpr 64 := .extract 0 64 index
  let valid := BVExpr.bin (.un .not (nonzeroBits (.extract 64 192 index))) .and
    (.extract 0 1 (borrow low size))
  let failed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow (scalarInput 5) (scalarConstant 3)) .or
      (.bin (borrow (scalarInput 6) (scalarConstant 1)) .or
        (borrow (scalarConstant 1024) (scalarInput 6)))
  let performed : BVExpr 1 := if pessimistic then .un .not failed else .const 1
  let sourceActive := BVExpr.bin performed .and valid
  let address := add64 base low
  let wordIndex := BVExpr.shiftRight address (.const (5 : BitVec 8))
  let offset : BVExpr 5 := .extract 0 5 address
  let remaining := sub size low
  let short : BVExpr 1 := .extract 0 1 (borrow remaining (scalarConstant 32))
  let take : BVExpr 6 := .extract 0 6 <| scalarChoice sourceActive
    (scalarChoice short remaining (scalarConstant 32)) (scalarConstant 0)
  let endOffset : BVExpr 7 := .bin (zeroExtend offset 2) .add (zeroExtend take 1)
  let crosses : BVExpr 1 := .extract 7 1 (sub (.const (32 : BitVec 8)) (zeroExtend endOffset 1))
  let secondActive := BVExpr.bin sourceActive .and crosses
  let shift : BVExpr 8 := .append offset (.const (0 : BitVec 3)) rfl
  let opposite : BVExpr 9 := sub (.const 256) (zeroExtend shift 1)
  let window := BVExpr.bin (.shiftLeft (.var 11 : BVExpr 256) shift) .or
    (.shiftRight (.var 12 : BVExpr 256) opposite)
  let mask : BVExpr 256 := .un .not (.shiftRight (.const (~~~(0 : BitVec 256)))
    (.append take (.const (0 : BitVec 3)) rfl : BVExpr 9))
  let result := BVExpr.bin window .and mask
  let active := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    sub (scalarInput 5) (scalarConstant 3),sub (scalarInput 6) (scalarConstant 1),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),wordIndex,
    add64 wordIndex (scalarConstant 1),fetched,zeroExtend performed 63,
    zeroExtend sourceActive 63,zeroExtend secondActive 63,zeroExtend active 63,owner,space] ++
    wordLimbs result
  let allowedSpace := BVExpr.bin (.un .not (nonzero64 space)) .or
    (.un .not (nonzero64 (.bin space .xor (scalarConstant 2))))
  let endAddress : BVExpr 65 := .bin (zeroExtend base 1) .add (zeroExtend size 1)
  let guards := [
    carry (scalarInput 3),borrow (scalarInput 3) (scalarConstant 1),
    gated performed (carry (scalarInput 4)),
    gated performed (zeroExtend (.un .not allowedSpace) 63),
    gated performed (zeroExtend (.extract 64 1 endAddress) 63),
    gated performed (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 13)),
    gated performed (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 14)),
    gated sourceActive (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 15)),
    gated secondActive (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 16)),
    gated active (borrow (sub (scalarInput 3) (scalarConstant 1)) (scalarInput 17))] ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
      else [zeroExtend failed 63,
        .bin fetched .xor (.bin (scalarInput 18) .and (scalarConstant 255)),
        .shiftRight (scalarInput 18) (.const (16 : BitVec 8))])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,256,256,256,256,256,
    64,64,64,64,64,64,64] expr
  let choose := fun selector yes no => PortWord.select selector yes no
  let old := laneInputs 12 4
  let metadata := laneInputs 16 4
  let first := laneInputs 20 4
  let second := laneInputs 24 4
  let code := laneInputs 8 4
  let record := fun key time value => copyMemory (outputWord 13) (outputWord 12) key time value
  return {
    name := s!"opcode_53_{if pessimistic then "pessimistic" else "variant_1"}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      control (constantWord (if pessimistic then 0x35 else 0x135))
        (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 34),
      memory 3 (inputWord 1) (outputWord 3) (inputWord 28) old,
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 29) metadata,
      record (outputWord 5) (inputWord 30) first,
      record (outputWord 6) (inputWord 31) second,
      memory 5 (inputWord 2) (outputWord 4) (inputWord 32) code]
    sends := #[
      control (if pessimistic then constantWord 65536 else inputWord 33)
        (outputWord 0) (choose 8 (outputWord 1) (inputWord 4))
        (if pessimistic then constantWord 0 else outputWord 2) (inputWord 6) (inputWord 34),
      memory 3 (inputWord 1) (outputWord 3) (choose 8 (inputWord 3) (inputWord 28))
        (chooseWords 8 (laneOutputs 14 4) old),
      memory 4 (inputWord 1) (constantWord 0x100) (choose 8 (inputWord 3) (inputWord 29)) metadata,
      record (outputWord 5) (choose 9 (inputWord 3) (inputWord 30)) first,
      record (outputWord 6) (choose 10 (inputWord 3) (inputWord 31)) second,
      memory 5 (inputWord 2) (outputWord 4) (choose 11 (inputWord 3) (inputWord 32)) code] }

def calldataComponents : Except String (Array NamedCircuit) := do
  let mut result ← environmentComponents
  for pessimistic in [false,true] do result := result.push (← calldataLoad pessimistic)
  return result

end ZkEvm.Circuit
