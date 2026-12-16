import ZkEvm.Circuit.Fault

/-! EXP uses an opcode continuation and a ranked private arithmetic job.
Flags103–106 belong exclusively to this implementation. The job has no
frame/RAM/KV ports and calls existing replaceable integer multiplication. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def expWord (first : Nat) : BVExpr 256 :=
  .append (scalarInput (first+3)) (.append (scalarInput (first+2))
    (.append (scalarInput (first+1)) (scalarInput first) rfl) rfl) rfl

def expSelect {width : Nat} (condition : BVExpr 1) (yes no : BVExpr width) : BVExpr width :=
  .bin no .xor (.bin (.bin yes .xor no) .and (.replicate width condition (by omega)))

def expGas : BVExpr 32 := .extract 0 32 (scalarInput 5)
def expHeight : BVExpr 11 := .extract 0 11 (scalarInput 6)
def expIndex (distance : Nat) : BVExpr 64 :=
  zeroExtend (rippleSubtract expHeight (.const (.ofNat 11 distance))) 53

def expBaseFailed : BVExpr 1 :=
  .bin (unsignedLess expGas (.const 10)) .or
    (.bin (unsignedLess expHeight (.const 2)) .or (unsignedLess (.const 1024) expHeight))

/-- Byte bitmap32, length6, exact fee11≤1610; no256-bit length shifter. -/
def expPrice (exponent : BVExpr 256) : BVExpr 11 :=
  let bitmap : BVExpr 32 := (List.range 32).foldl (fun result byte =>
    .bin result .xor (.un (.rotateLeft byte) (.extract 0 32
      (anyBit (.extract (8*byte) 8 exponent))))) (.const 0)
  let count : BVExpr 6 := rippleSubtract (.const 32) (.extract 0 6 (.un .clz bitmap))
  let wide : BVExpr 11 := zeroExtend count 5
  let times50 := (rippleAdd (.shiftLeft wide (.const (5 : BitVec 4)))
    (.shiftLeft wide (.const (4 : BitVec 4)))).1
  (rippleAdd (rippleAdd times50 (.shiftLeft wide (.const (1 : BitVec 4)))).1 (.const 10)).1

def expComponent (name : String) (inputs : Nat) (ordinary guards : List (BVExpr 64))
    (receives sends : Array (Array PortWord)) (calls : Array CircuitCall := #[]) :
    Except String NamedCircuit := do
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := name
    circuit := ← lower (Array.replicate inputs 64) expression,
    receives := receives
    sends := sends
    calls := calls
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- J=run/frame/ticket; stage0 before bit,1 after bit; multiply action0=A·P,1=P². -/
def expPacket (flag : Nat) (phase : PortWord) (remaining accumulator power : Array PortWord)
    (haveAccumulator : PortWord) : Array PortWord :=
  #[constantWord flag,inputWord 0,inputWord 1,inputWord 2,phase] ++
    remaining ++ accumulator ++ power ++ #[haveAccumulator]

/-- Inputs14=control8,e4,eTS,paid. Base failure permits a cancelling exponent
pair; a dynamic-only failure requires its actual strict timestamp progress. -/
def expSourceAbort : Except String NamedCircuit := do
  let active := BVExpr.un .not expBaseFailed
  let failed := BVExpr.bin expBaseFailed .or
    (unsignedLess expGas (zeroExtend (expPrice (expWord 8)) 21))
  let ordinary := [add64 (scalarInput 3) (.const 1),zeroExtend expGas 32,
    zeroExtend expHeight 53,expIndex 2,zeroExtend active 63]
  let guards := [zeroExtend (.un .not failed) 63,carry (scalarInput 3),
    borrow (scalarInput 3) (.const 1),gated active (timestampGuard (scalarInput 12) (scalarInput 3))]
  let exponent := laneInputs 8 4
  expComponent "opcode_EXP_0x0A_source_abort" 14 ordinary guards
    #[control (constantWord 10) (inputWord 3) (inputWord 4) (outputWord 1) (outputWord 2) (inputWord 13),
      memory 3 (inputWord 1) (outputWord 3) (inputWord 12) exponent]
    #[control (constantWord 65536) (outputWord 0) (inputWord 4) (constantWord 0) (outputWord 2) (inputWord 13),
      memory 3 (inputWord 1) (outputWord 3) (.select 4 (inputWord 3) (inputWord 12)) exponent]

inductive ExpEntryMode where
  | zero | one | bit | powerTwo | evenLarge | begin
  deriving BEq

/-- Successful direct cases or general job launch. All widths at actual
control ports are32/11, and all successor dispatch is actual fetched byte. -/
def expEntry (mode : ExpEntryMode) : Except String NamedCircuit := do
  let zero := mode == .zero
  let one := mode == .one
  let bit := mode == .bit
  let powerTwo := mode == .powerTwo
  let evenLarge := mode == .evenLarge
  let begin := mode == .begin
  let base : BVExpr 256 := if zero then .const 0 else if bit then
      zeroExtend (.extract 0 1 (scalarInput 12)) 255
    else if powerTwo then .shiftLeft (.const 1) (.extract 0 8 (scalarInput 12))
    else if evenLarge then .bin (expWord 12) .and (.const (~~~(1 : BitVec 256)))
    else expWord 12
  let exponent : BVExpr 256 := if zero then .const 0 else if one then .const 1
    else if bit then expWord 13 else if powerTwo then zeroExtend (.extract 0 8 (scalarInput 13)) 248
    else expWord 16
  let product : BVExpr 16 := .bin (zeroExtend (.extract 0 8 (scalarInput 12)) 8) .mul
    (zeroExtend (.extract 0 8 (scalarInput 13)) 8)
  let result : BVExpr 256 := if zero then .const 1 else if one || bit then base
    else if powerTwo then .bin (.shiftLeft (.const 1) (.extract 0 8 product)) .and
      (.replicate 256 (.un .not (anyBit (.extract 8 8 product))) rfl)
    else .const 0
  let (inputs,baseTS,exponentTS,codeTS,paid) := if zero then (15,0,12,13,14)
    else if one then (20,16,17,18,19) else if bit then (21,17,18,19,20)
    else if powerTwo then (18,14,15,16,17) else (24,20,21,22,23)
  let price : BVExpr 11 := if zero then .const 10 else if one || powerTwo then .const 60
    else expPrice exponent
  let active := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated active (instructionByte (expWord 8) (scalarInput 4))
  let defined := opcodeDefined fetched
  let ordinary := [add64 (scalarInput 3) (.const 1),add64 (scalarInput 4) (.const 1),
    zeroExtend expGas 32,zeroExtend expHeight 53,expIndex 1,expIndex 1,expIndex 2,
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),
    expSelect defined fetched (.const 65536),
    zeroExtend (expSelect defined (rippleSubtract expGas (zeroExtend price 21)) (.const 0)) 32,
    zeroExtend active 63] ++ wordLimbs result ++ wordLimbs base ++ wordLimbs exponent
  let mut guards := [zeroExtend expBaseFailed 63,
    zeroExtend (unsignedLess expGas (zeroExtend price 21)) 63,
    carry (scalarInput 3),borrow (scalarInput 3) (.const 1),carry (scalarInput 4),
    timestampGuard (scalarInput exponentTS) (scalarInput 3),
    gated active (timestampGuard (scalarInput codeTS) (scalarInput 3))]
  if !zero then guards := guards ++ [timestampGuard (scalarInput baseTS) (scalarInput 3)]
  if !zero && !one then guards := guards ++ [zeroExtend (.un .not
    (if evenLarge then anyBit (.extract 8 248 exponent) else anyBit (.extract 1 255 exponent))) 63]
  let raw := laneInputs 8 4
  let mut receives := #[control (constantWord 10) (inputWord 3) (inputWord 4)
    (outputWord 2) (outputWord 3) (inputWord paid),
    memory 3 (inputWord 1) (outputWord 6) (inputWord exponentTS) (laneOutputs 19 4),
    memory 5 (inputWord 2) (outputWord 7) (inputWord codeTS) raw]
  let mut sends := #[memory 5 (inputWord 2) (outputWord 7)
    (.select 10 (inputWord 3) (inputWord codeTS)) raw]
  if !zero then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 5) (inputWord baseTS) (laneOutputs 15 4))
    sends := sends.push (memory 3 (inputWord 1) (outputWord 5) (inputWord 3) (laneOutputs 15 4))
  if begin then
    sends := sends ++ #[
      #[constantWord 104,inputWord 0,inputWord 1,inputWord 3,inputWord 2,outputWord 0,
        outputWord 1,outputWord 9,outputWord 4,inputWord 7,inputWord paid,outputWord 8],
      #[constantWord 103,inputWord 0,inputWord 1,inputWord 3,constantWord 0] ++
        laneOutputs 19 4 ++ #[constantWord 1,constantWord 0,constantWord 0,constantWord 0] ++
        laneOutputs 15 4 ++ #[constantWord 0]]
  else
    sends := sends ++ #[control (outputWord 8) (outputWord 0) (outputWord 1)
      (outputWord 9) (outputWord 4) (inputWord paid),
      memory 3 (inputWord 1) (outputWord 6) (inputWord 3) (laneOutputs 11 4)]
  let componentSuffix := if zero then "zero_exponent" else if one then "one_exponent" else if bit then "base_bit"
    else if powerTwo then "power_two" else if evenLarge then "even_large_exponent" else "begin"
  expComponent (opcodeComponentName 0x0a componentSuffix) inputs ordinary guards receives sends

/-- Inputs15=Saved11payload,r4; the entry already consumed the lower endpoint. -/
def expResume : Except String NamedCircuit := do
  let height : BVExpr 11 := .extract 0 11 (scalarInput 7)
  let ordinary := [zeroExtend height 53,zeroExtend (rippleSubtract height (.const 1)) 53,
    zeroExtend (.extract 0 32 (scalarInput 6)) 32]
  expComponent "helper_EXP_0x0A_resume" 15 ordinary []
    #[#[constantWord 104] ++ laneInputs 0 6 ++ #[outputWord 2,outputWord 0] ++ laneInputs 8 3,
      #[constantWord 106,inputWord 0,inputWord 1,inputWord 2] ++ laneInputs 11 4]
    #[#[constantWord 2,inputWord 10,inputWord 0,inputWord 4,inputWord 1,inputWord 3,
        inputWord 5,outputWord 2,outputWord 0,inputWord 8,inputWord 9],
      memory 3 (inputWord 1) (outputWord 1) (inputWord 2) (laneInputs 11 4)]

/-- even16=[J3,R4,A4,P4,hasAccumulator]. Receive reconstructs even R and A1 if have0. -/
def expBitEven : Except String NamedCircuit := do
  let hasAccumulator := .extract 0 1 (scalarInput 15)
  let remaining := BVExpr.bin (expWord 3) .and (.const (~~~(1 : BitVec 256)))
  let accumulator := expSelect hasAccumulator (expWord 7) (.const 1)
  let ordinary := wordLimbs remaining ++ wordLimbs (.shiftRight remaining (.const (1 : BitVec 8))) ++
    wordLimbs accumulator ++ [zeroExtend hasAccumulator 63]
  expComponent "helper_EXP_0x0A_bit_even" 16 ordinary [zeroExtend (.un .not (anyBit remaining)) 63]
    #[expPacket 103 (constantWord 0) (laneOutputs 0 4) (laneOutputs 8 4) (laneInputs 11 4) (outputWord 12)]
    #[expPacket 103 (constantWord 1) (laneOutputs 4 4) (laneOutputs 8 4) (laneInputs 11 4) (outputWord 12)]

/-- seed11=[J3,R4,P4], receive A1/have0; first selected power requires no product. -/
def expBitSeed : Except String NamedCircuit := do
  let remaining := BVExpr.bin (expWord 3) .or (.const 1)
  let ordinary := wordLimbs remaining ++ wordLimbs (.shiftRight remaining (.const (1 : BitVec 8)))
  expComponent "helper_EXP_0x0A_bit_seed" 11 ordinary []
    #[expPacket 103 (constantWord 0) (laneOutputs 0 4)
      #[constantWord 1,constantWord 0,constantWord 0,constantWord 0] (laneInputs 7 4) (constantWord 0)]
    #[expPacket 103 (constantWord 1) (laneOutputs 4 4) (laneInputs 7 4) (laneInputs 7 4) (constantWord 1)]

/-- odd15=[J3,R4,A4,P4], receive have1. -/
def expBitMultiply : Except String NamedCircuit := do
  let remaining := BVExpr.bin (expWord 3) .or (.const 1)
  let ordinary := wordLimbs remaining ++ wordLimbs (.shiftRight remaining (.const (1 : BitVec 8)))
  expComponent "helper_EXP_0x0A_bit_multiply" 15 ordinary []
    #[expPacket 103 (constantWord 0) (laneOutputs 0 4) (laneInputs 7 4) (laneInputs 11 4) (constantWord 1)]
    #[expPacket 105 (constantWord 0) (laneOutputs 4 4) (laneInputs 7 4) (laneInputs 11 4) (constantWord 1)]

/-- continue16 shares even layout, requiring q>0 without a second shift. -/
def expAfterContinue : Except String NamedCircuit := do
  let hasAccumulator := .extract 0 1 (scalarInput 15)
  let ordinary := wordLimbs (expSelect hasAccumulator (expWord 7) (.const 1)) ++ [zeroExtend hasAccumulator 63]
  expComponent "helper_EXP_0x0A_after_continue" 16 ordinary [zeroExtend (.un .not (anyBit (expWord 3))) 63]
    #[expPacket 103 (constantWord 1) (laneInputs 3 4) (laneOutputs 0 4) (laneInputs 11 4) (outputWord 4)]
    #[expPacket 105 (constantWord 1) (laneInputs 3 4) (laneOutputs 0 4) (laneInputs 11 4) (outputWord 4)]

/-- finish11=[J3,A4,P4], receive literal q0/have1 and retire the cursor. -/
def expAfterFinish : Except String NamedCircuit :=
  expComponent "helper_EXP_0x0A_after_finish" 11 [] []
    #[expPacket 103 (constantWord 1) (Array.replicate 4 (constantWord 0))
      (laneInputs 3 4) (laneInputs 7 4) (constantWord 1)]
    #[#[constantWord 106,inputWord 0,inputWord 1,inputWord 2] ++ laneInputs 3 4]

/-- multiply19/21/21=[J3,action,R4,A4,P4,hasAccumulator,product2/4/4]. Narrow
selected factors are reconstructed in receive. A may stay wide during P².
Full narrow products retain128/256 bits; have0/A1 is inherited from continue. -/
def expMultiply (width : Nat) : Except String NamedCircuit := do
  let action := .extract 0 1 (scalarInput 3)
  let rawAccumulator := expWord 8
  let rawPower := expWord 12
  let narrow := if width = 64 then zeroExtend (.extract 0 64 rawPower) 192
    else if width = 128 then zeroExtend (.extract 0 128 rawPower) 128 else rawPower
  let narrowAccumulator := if width = 64 then zeroExtend (.extract 0 64 rawAccumulator) 192
    else if width = 128 then zeroExtend (.extract 0 128 rawAccumulator) 128 else rawAccumulator
  let hasAccumulator := expSelect action (.extract 0 1 (scalarInput 16)) (.const 1)
  let accumulator := expSelect action rawAccumulator narrowAccumulator
  let left := wordChoice action narrow accumulator
  let product := if width = 64 then zeroExtend
      (BVExpr.append (scalarInput 18) (scalarInput 17) rfl) 128 else expWord 17
  let ordinary := [zeroExtend action 63,zeroExtend hasAccumulator 63] ++ wordLimbs accumulator ++
    wordLimbs narrow ++ wordLimbs left ++ wordLimbs (wordChoice action accumulator product) ++
    wordLimbs (wordChoice action product narrow) ++ [zeroExtend (.un .not action) 63]
  let resultWords := if width = 64 then 2 else 4
  let factors := if width = 64 then #[outputWord 10,outputWord 6]
    else if width = 128 then #[outputWord 10,outputWord 11,outputWord 6,outputWord 7]
    else laneOutputs 10 4 ++ laneOutputs 6 4
  let callee := if width = 64 then "integer_mul64_wide" else if width = 128 then "integer_mul128_wide"
    else "integer_mul256_low"
  expComponent (opcodeHelperName 0x0a s!"multiply_{width}") (17+resultWords) ordinary []
    #[expPacket 105 (outputWord 0) (laneInputs 4 4) (laneOutputs 2 4) (laneOutputs 6 4) (outputWord 1)]
    #[expPacket 103 (outputWord 22) (laneInputs 4 4) (laneOutputs 14 4) (laneOutputs 18 4) (outputWord 1)]
    #[{ callee, arguments := factors, results := laneInputs 17 resultWords }]

def exponentiationWorkers : Except String (Array NamedCircuit) := do
  return #[← expSourceAbort,← expEntry .zero,← expEntry .one,← expEntry .bit,
    ← expEntry .powerTwo,← expEntry .evenLarge,← expEntry .begin,← expResume,
    ← expBitEven,← expBitSeed,← expBitMultiply,← expAfterContinue,← expAfterFinish,
    ← expMultiply 64,← expMultiply 128,← expMultiply 256]

end ZkEvm.Circuit
