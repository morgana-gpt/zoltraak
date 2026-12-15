import ZkEvm.Circuit.IdentityPrecompile

/-! Root-native transport. The owned root token selects a root halt, and
root identity returns its immutable input view without a child-RAM copy.
Admission, state rollback and public-output authentication are separate. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def rootFrameToken (run frame : PortWord) : Array PortWord :=
  #[constantWord 72,run,frame]

def rootExecutionResult (run frame clock status gas space owner offset size : PortWord) : Array PortWord :=
  #[constantWord 71,run,frame,clock,status,gas,space,owner,offset,size]

/-- Local inputs are the eight halt fields without flag16. Exact run/frame
matching binds the halt to its once-only root authorization. -/
def rootHaltAdapter : Except String NamedCircuit := do
  return {
    name := "root_halt_adapter"
    circuit := ← lower (Array.replicate 8 64) (scalarInput 0)
    receives := #[rootFrameToken (inputWord 0) (inputWord 1),#[constantWord 16] ++ laneInputs 0 8]
    sends := #[rootExecutionResult (inputWord 0) (inputWord 1) (inputWord 2)
      (inputWord 3) (inputWord 4) (constantWord 0) (inputWord 5) (inputWord 6) (inputWord 7)] }

/-- On the36-bit length domain, ceil(length/32) fits32bits and the exact
15+3·words quote fits33bits. No wrapped64-bit length addition is used. -/
def rootIdentityPrice (length : BVExpr 36) : BVExpr 33 :=
  let rounded : BVExpr 37 := .bin (zeroExtend length 1) .add (.const 31)
  let words : BVExpr 32 := .extract 5 32 rounded
  let wide : BVExpr 33 := zeroExtend words 1
  .bin (.bin (.shiftLeft wide (.const (1 : BitVec 8))) .add wide) .add (.const 15)

/-- Inputs: run,root frame,clock,gas,input owner,64-bit byte offset,
length,old cold100 timestamp. Gas is canonical32-bit at the native port.
Success binds length36 at its descriptor port; OOG authenticates all64bits. -/
def rootIdentity (fails : Bool) : Except String NamedCircuit := do
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 3)
  let length : BVExpr 36 := .extract 0 36 (scalarInput 6)
  let quote := rootIdentityPrice length
  let highLength := anyBit (.extract 36 28 (scalarInput 6))
  let unaffordable := unsignedLess (zeroExtend gas 1) quote
  let failed := BVExpr.bin highLength .or unaffordable
  let remaining : BVExpr 33 := rippleSubtract (zeroExtend gas 1) quote
  let nonempty := anyBit length
  let endpoint := rippleAdd (zeroExtend (scalarInput 5) 1) (zeroExtend length 29)
  let ordinary := [zeroExtend gas 32,add64 (scalarInput 2) (.const 1),
    zeroExtend (.extract 0 32 remaining) 32,zeroExtend length 28,
    zeroExtend nonempty 63,
    .shiftLeft (zeroExtend nonempty 63) (.const (1 : BitVec 8)),
    gated nonempty (scalarInput 4),gated nonempty (scalarInput 5)]
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 7) (scalarInput 2),
    zeroExtend (if fails then .un .not failed else unaffordable) 63] ++
    (if fails then [] else [gated nonempty (zeroExtend (.extract 64 1 endpoint.1) 63)])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 4,inputWord 5,if fails then inputWord 6 else outputWord 3,constantWord 2]
  return {
    name := if fails then "root_identity_out_of_gas" else "root_identity"
    circuit := ← lower (Array.replicate 8 64) expression
    receives := #[rootFrameToken (inputWord 0) (inputWord 1),
      #[constantWord 30,inputWord 0,inputWord 1,inputWord 2,constantWord 4,
        constantWord 0,constantWord 0,outputWord 0,constantWord 0,constantWord 0,constantWord 0],
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor]
    sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor,
      rootExecutionResult (inputWord 0) (inputWord 1) (outputWord 1)
        (constantWord (if fails then 2 else 0)) (if fails then constantWord 0 else outputWord 2)
        (if fails then constantWord 0 else outputWord 5)
        (if fails then constantWord 0 else outputWord 6)
        (if fails then constantWord 0 else outputWord 7)
        (if fails then constantWord 0 else outputWord 3)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootNativeWorkers : Except String (Array NamedCircuit) := do
  return #[← rootHaltAdapter,← rootIdentity false,← rootIdentity true]

end ZkEvm.Circuit
