import ZkEvm.Circuit.CallEntry

/-! The identity precompile consumes CALL's native-control packet. Its
input view belongs to suspended-parent RAM; output is copied to child RAM
before returning so later parent writes cannot change the return data. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive IdentityCase where
  | empty | copy | outOfGas
  deriving DecidableEq

def identityPrice (length : BVExpr 26) : BVExpr 64 :=
  let rounded : BVExpr 27 := .bin (zeroExtend length 1) .add (.const 31)
  let words : BVExpr 22 := .extract 5 22 rounded
  let tripled : BVExpr 24 := .bin
    (.shiftLeft (zeroExtend words 2) (.const (1 : BitVec 8))) .add (zeroExtend words 2)
  zeroExtend (.bin tripled .add (.const 15)) 40

/-- Inputs: run, child frame, clock, gas, source owner, source byte
offset, source byte count, and the previous cold-descriptor timestamp.
CALL launch establishes namespace0 and affordable26-bit input geometry. -/
def identityPrecompile (kind : IdentityCase) : Except String NamedCircuit := do
  let empty := kind == .empty
  let copies := kind == .copy
  let fails := kind == .outOfGas
  let gas := zeroExtend (.extract 0 32 (scalarInput 3)) 32
  let length : BVExpr 26 := if empty then .const 0 else .extract 0 26 (scalarInput 6)
  let offset : BVExpr 64 := if copies then zeroExtend (.extract 0 26 (scalarInput 5)) 38
    else scalarInput 5
  let price := identityPrice length
  let ordinary := [add64 (scalarInput 2) (.const 1),scalarSubtract gas price,
    zeroExtend length 38,offset]
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 7) (scalarInput 2),
    zeroExtend (if fails then .un .not (scalarLess gas price) else scalarLess gas price) 63] ++
    (if copies then [zeroExtend (.un .not (anyBit length)) 63] else [])
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 4,outputWord 3,outputWord 2,constantWord 0]
  let halt := #[constantWord 16,inputWord 0,inputWord 1,outputWord 0,
    constantWord (if fails then 2 else 0),(if fails then constantWord 0 else outputWord 1),
    constantWord 0,constantWord 0,constantWord 0]
  return {
    name := s!"native_identity_{if empty then "empty" else if copies then "copy" else "out_of_gas"}"
    circuit := ← lower (Array.replicate 8 64) expression
    zeroInputs := copyScalarBounds 3 32
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      #[constantWord 30,inputWord 0,inputWord 1,inputWord 2,constantWord 4,
        constantWord 0,constantWord 0,inputWord 3,constantWord 0,constantWord 0,constantWord 0],
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor]
    sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor] ++
      (if copies then #[
        #[constantWord 17,inputWord 0,inputWord 2,outputWord 0,constantWord 0,
          inputWord 4,outputWord 3,inputWord 1,constantWord 0,outputWord 2,outputWord 2,constantWord 0],
        #[constantWord 48,inputWord 0,inputWord 1,inputWord 2,outputWord 1,outputWord 2]]
      else #[halt]) }

def identityPrecompileResume : Except String NamedCircuit := do
  return {
    name := "native_identity_resume"
    circuit := ← lower (Array.replicate 6 64)
      (timestampGuard (scalarInput 2) (scalarInput 5))
    zeroOutputs := Array.range 64
    receives := #[#[constantWord 48] ++ laneInputs 0 5,
      #[constantWord 6,inputWord 0,inputWord 2,inputWord 5]]
    sends := #[#[constantWord 16,inputWord 0,inputWord 1,inputWord 5,
      constantWord 0,inputWord 3,inputWord 1,constantWord 0,inputWord 4]] }

def identityPrecompileWorkers : Except String (Array NamedCircuit) := do
  return #[← identityPrecompile .empty,← identityPrecompile .copy,
    ← identityPrecompile .outOfGas,← identityPrecompileResume]

end ZkEvm.Circuit
