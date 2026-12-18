import ZkEvm.Circuit.IdentityPrecompile

/-! A bounded address-1 success worker. The public receipt is a mandatory
outer cryptographic obligation, not a secp256k1 relation inside this circuit.
Only aligned 128-byte input / 32-byte successful output is installed here. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Shared with NativeReceiptV1. Reservation requires the prepared-port audit. -/
def nativeReceiptV1Tag : Nat := 0x4e41544956453031

/-- Input ABI (all scalar64): 0 run, 1 child, 2 start clock, 3 gas,
4 suspended-parent RAM owner, 5 aligned byte offset, 6 descriptor prior clock,
7 child output-RAM prior clock, 8..23 four input words (LE64 limbs per
big-endian 32-byte chunk), 24..27 their prior clocks, 28..31 output limbs.
The child descriptor itself binds length128 and namespace0. -/
def ecrecoverPrecompileSuccess : Except String NamedCircuit := do
  let clock := scalarInput 2
  let gas := scalarInput 3
  let offset := scalarInput 5
  let base := BVExpr.shiftRight offset (.const (5 : BitVec 8))
  let ordinary := [add64 clock (.const 1),scalarSubtract gas (.const 3000)] ++
    (List.range 4).map (fun index => add64 base (scalarConstant index))
  let guards := [carry clock,borrow gas (.const 3000),
    .bin offset .and (.const 31),
    zeroExtend (.extract 26 38 (add64 offset (.const 128))) 26,
    timestampGuard (scalarInput 6) clock,timestampGuard (scalarInput 7) clock] ++
    (List.range 4).map (fun index => timestampGuard (scalarInput (24+index)) clock)
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 4,inputWord 5,constantWord 128,constantWord 0]
  let result := laneInputs 28 4
  let receipt := #[constantWord nativeReceiptV1Tag,constantWord 1,
    inputWord 0,inputWord 1,inputWord 2,outputWord 0,constantWord 1,
    inputWord 3,outputWord 1,constantWord 128,constantWord 32,constantWord 1] ++
      laneInputs 8 16 ++ result
  let mut receives := #[
    #[constantWord 30,inputWord 0,inputWord 1,inputWord 2,constantWord 1,
      constantWord 0,constantWord 0,inputWord 3,constantWord 0,constantWord 0,constantWord 0],
    memory 4 (inputWord 1) (constantWord 0x100) (inputWord 6) descriptor,
    memory 0 (inputWord 1) (constantWord 0) (inputWord 7)
      (Array.replicate 4 (constantWord 0))]
  let mut sends := #[
    memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor,
    memory 0 (inputWord 1) (constantWord 0) (inputWord 2) result,
    receipt,
    #[constantWord 16,inputWord 0,inputWord 1,outputWord 0,constantWord 0,
      outputWord 1,inputWord 1,constantWord 0,constantWord 32]]
  for index in [:4] do
    let record := fun time => memory 0 (inputWord 4) (outputWord (2+index)) time
      (laneInputs (8+4*index) 4)
    receives := receives.push (record (inputWord (24+index)))
    sends := sends.push (record (inputWord 2))
  return {
    name := "native_ecrecover_success_aligned128_v1"
    circuit := ← lower (Array.replicate 32 64) expression
    zeroInputs := copyScalarBounds 3 32 ++ copyScalarBounds 5 26 ++
      copyScalarBounds 30 32 ++ copyScalarBounds 31 0
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length)
    receives
    sends }

def ecrecoverPrecompileWorkers : Except String (Array NamedCircuit) := do
  return #[← ecrecoverPrecompileSuccess]

end ZkEvm.Circuit
