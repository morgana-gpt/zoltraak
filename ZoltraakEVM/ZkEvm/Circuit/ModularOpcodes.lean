import ZkEvm.Circuit.Fault

/-! ADDMOD/MULMOD use full-precision pure integer helpers. Source aborts and
m0/1 are pooled without expensive calls. Completed undefined-successor
paths retain the actual operation before entering shared fault65536. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Low-bit family selection binds byte08/09 at the execution-control port.
No conformation label or high private bits enter ordinary dispatch. -/
def modularSourceByte (input : Nat) : BVExpr 64 :=
  .bin (.const 8) .or (zeroExtend (.extract 0 1 (scalarInput input)) 63)

/-- Profile-width gas and stack height. Their canonical zero extensions are
bound at the control ports; discarded private high bits have no semantics. -/
def modularGas : BVExpr 32 := .extract 0 32 remainingGas

def modularHeight : BVExpr 11 := .extract 0 11 stackHeight

/-- Fixed valid stack/gas domain shared by every completed body. -/
def modularSourceFailed : BVExpr 1 :=
  .bin (unsignedLess modularGas (.const 8)) .or
    (.bin (unsignedLess modularHeight (.const 3)) .or
      (unsignedLess (.const 1024) modularHeight))

/-- Inputs33: control0..7,rawROM8..11,a12..15,b16..19,m20..23,
expected remainder24..27,aTS28,bTS29,mTS30,codeTS31,paidMemory32.
The narrow body binds a/b/m/r as zero-extended64-bit words structurally. -/
def modularOpcode (multiply narrow : Bool) (nextFault : Bool := false) : Except String NamedCircuit := do
  let active := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let modulus : BVExpr 256 := .var 11
  let modulusValid := if narrow then anyBit (.extract 1 63 modulus) else anyBit (.extract 1 255 modulus)
  let ordinary := [add64 (scalarInput 3) (.const 1),add64 (scalarInput 4) (.const 1),
    zeroExtend (rippleSubtract modularGas (.const 8)) 32,zeroExtend (rippleSubtract modularHeight (.const 2)) 53,
    zeroExtend (rippleSubtract modularHeight (.const 1)) 53,zeroExtend (rippleSubtract modularHeight (.const 2)) 53,
    zeroExtend (rippleSubtract modularHeight (.const 3)) 53,.shiftRight (scalarInput 4) (.const (5 : BitVec 8)),
    fetched,zeroExtend active 63,zeroExtend modularGas 32,zeroExtend modularHeight 53]
  let guards := [zeroExtend modularSourceFailed 63,
    zeroExtend (.un .not modulusValid) 63,carry (scalarInput 3),borrow (scalarInput 3) (.const 1),
    carry (scalarInput 4),timestampGuard (scalarInput 13) (scalarInput 3),
    timestampGuard (scalarInput 14) (scalarInput 3),timestampGuard (scalarInput 15) (scalarInput 3),
    gated active (timestampGuard (scalarInput 16) (scalarInput 3)),
    zeroExtend (if nextFault then opcodeDefined fetched else .un .not (opcodeDefined fetched)) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let opcode := if multiply then 9 else 8
  let value := fun first => if narrow then
      #[inputWord first,constantWord 0,constantWord 0,constantWord 0] else laneInputs first 4
  let a := value 12
  let b := value 16
  let m := value 20
  let result := value 24
  let raw := laneInputs 8 4
  return {
    name := if nextFault then opcodeComponentName opcode "next_fault" else
      opcodeComponentName opcode s!"variant_{if narrow then 2 else 1}"
    circuit := ← lower (Array.replicate 8 64 ++ Array.replicate 5 256 ++ Array.replicate 5 64) expression
    receives := #[control (constantWord opcode) (inputWord 3) (inputWord 4)
      (outputWord 10) (outputWord 11) (inputWord 32),
      memory 3 (inputWord 1) (outputWord 4) (inputWord 28) a,
      memory 3 (inputWord 1) (outputWord 5) (inputWord 29) b,
      memory 3 (inputWord 1) (outputWord 6) (inputWord 30) m,
      memory 5 (inputWord 2) (outputWord 7) (inputWord 31) raw]
    sends := #[control (if nextFault then constantWord 65536 else outputWord 8)
      (outputWord 0) (outputWord 1) (if nextFault then constantWord 0 else outputWord 2)
      (outputWord 3) (inputWord 32),
      memory 3 (inputWord 1) (outputWord 4) (inputWord 3) a,
      memory 3 (inputWord 1) (outputWord 5) (inputWord 3) b,
      memory 3 (inputWord 1) (outputWord 6) (inputWord 3) result,
      memory 5 (inputWord 2) (outputWord 7) (.select 9 (inputWord 3) (inputWord 31)) raw]
    calls := #[{
      callee := opcodeHelperName (if multiply then 0x09 else 0x08)
        s!"integer_{if narrow then "64" else "256"}"
      arguments := if narrow then #[inputWord 12,inputWord 16,inputWord 20] else laneInputs 12 12
      results := if narrow then #[inputWord 24] else laneInputs 24 4 }]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs20: control8,rawROM4,modulus-hint4 at12..15,modulusTS16,
codeTS17,paidMemory18,sourceByte19 (20 scalars in total). Only the low
modulus bit appears at its stack receive; exact history matching enforces
m0/1. Neither a/b nor a heavy pure helper is visited. -/
def modularSmallModulus : Except String NamedCircuit := do
  let active := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated active (instructionByte (.var 8) (scalarInput 4))
  let defined := opcodeDefined fetched
  let ordinary := [modularSourceByte 13,zeroExtend (.extract 0 1 (.var 9 : BVExpr 256)) 63,
    add64 (scalarInput 3) (.const 1),add64 (scalarInput 4) (.const 1),
    zeroExtend (rippleSubtract modularHeight (.const 2)) 53,zeroExtend (rippleSubtract modularHeight (.const 3)) 53,
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,zeroExtend active 63,
    zeroExtend defined 63,gated defined (zeroExtend (rippleSubtract modularGas (.const 8)) 32),
    zeroExtend modularGas 32,zeroExtend modularHeight 53]
  let guards := [zeroExtend modularSourceFailed 63,carry (scalarInput 3),
    borrow (scalarInput 3) (.const 1),carry (scalarInput 4),
    timestampGuard (scalarInput 10) (scalarInput 3),
    gated active (timestampGuard (scalarInput 11) (scalarInput 3))]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zero := Array.replicate 4 (constantWord 0)
  let m := #[outputWord 1,constantWord 0,constantWord 0,constantWord 0]
  let raw := laneInputs 8 4
  return {
    name := opcodeFamilyComponentName #[0x08,0x09] "small_modulus"
    circuit := ← lower (Array.replicate 8 64 ++ #[256,256] ++ Array.replicate 4 64) expression
    receives := #[control (outputWord 0) (inputWord 3) (inputWord 4)
      (outputWord 11) (outputWord 12) (inputWord 18),
      memory 3 (inputWord 1) (outputWord 5) (inputWord 16) m,
      memory 5 (inputWord 2) (outputWord 6) (inputWord 17) raw]
    sends := #[control (.select 9 (outputWord 7) (constantWord 65536))
      (outputWord 2) (outputWord 3) (outputWord 10) (outputWord 4) (inputWord 18),
      memory 3 (inputWord 1) (outputWord 5) (inputWord 3) zero,
      memory 5 (inputWord 2) (outputWord 6) (.select 8 (inputWord 3) (inputWord 17)) raw]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs10=[run,frame,code,clock,pc,gas,height,codeSize,paidMemory,
sourceByte]. A real source abort authenticates only control, with no
operand/fetch/helper interactions. It preserves PC/height and burns gas. -/
def modularSourceAbort : Except String NamedCircuit := do
  let ordinary := [modularSourceByte 9,add64 (scalarInput 3) (.const 1),
    zeroExtend modularGas 32,zeroExtend modularHeight 53]
  let guards := [zeroExtend (.un .not modularSourceFailed) 63,
    carry (scalarInput 3),borrow (scalarInput 3) (.const 1)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := opcodeFamilyComponentName #[0x08,0x09] "source_abort"
    circuit := ← lower (Array.replicate 10 64) expression
    receives := #[control (outputWord 0) (inputWord 3) (inputWord 4)
      (outputWord 2) (outputWord 3) (inputWord 8)]
    sends := #[control (constantWord 65536) (outputWord 1) (inputWord 4)
      (constantWord 0) (outputWord 3) (inputWord 8)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def modularOpcodeWorkers : Except String (Array NamedCircuit) := do
  return #[← modularOpcode false false,← modularOpcode false true,
    ← modularOpcode true false,← modularOpcode true true,
    ← modularSmallModulus,← modularSourceAbort,
    ← modularOpcode false false true,← modularOpcode true false true]

end ZkEvm.Circuit
