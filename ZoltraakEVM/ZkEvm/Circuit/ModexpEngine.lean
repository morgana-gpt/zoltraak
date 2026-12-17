import ZkEvm.Circuit.WideRemainder

/-! Funded Osaka MODEXP execution. Flags 134–140 belong to this family.
The retained context holds paid gas and declared output size; ranked resource
loops prepare operands, certify arithmetic and materialize stable output. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def modexpPackFields (fields : List (Nat × BVExpr 64)) : BVExpr 64 :=
  fields.foldl (fun result field => .bin result .xor
    (.un (.rotateLeft field.1) field.2)) (.const 0)

def modexpResultPacked (gas : BVExpr 32) (modulusLength : BVExpr 11) : BVExpr 64 :=
  modexpPackFields [(0,zeroExtend gas 32),(32,zeroExtend modulusLength 53)]

def modexpPreparationPacked (baseLength exponentLength modulusLength : BVExpr 11)
    (stage : BVExpr 3) (modulusWidth exponentWidth : BVExpr 6) : BVExpr 64 :=
  modexpPackFields [(0,zeroExtend baseLength 53),(11,zeroExtend exponentLength 53),
    (22,zeroExtend modulusLength 53),(33,zeroExtend stage 61),
    (36,zeroExtend modulusWidth 58),(42,zeroExtend exponentWidth 58)]

def modexpNormalizationPacked (done : BVExpr 1) (role : BVExpr 2)
    (wordCount pairIndex highWidth lowWidth : BVExpr 6) : BVExpr 64 :=
  modexpPackFields [(0,zeroExtend done 63),(1,zeroExtend role 62),
    (3,zeroExtend wordCount 58),(9,zeroExtend pairIndex 58),
    (15,zeroExtend highWidth 58),(21,zeroExtend lowWidth 58)]

def modexpExponentPacked (head : BVExpr 1) (wordIndex : BVExpr 6) (bits : BVExpr 9)
    (modulusWidth : BVExpr 6) (accumulatorBank : BVExpr 3) : BVExpr 64 :=
  modexpPackFields [(0,zeroExtend head 63),(1,zeroExtend wordIndex 58),
    (7,zeroExtend bits 55),(16,zeroExtend modulusWidth 58),(22,zeroExtend accumulatorBank 61)]

def modexpModularPacked (operation phase : BVExpr 2) (pendingBit : BVExpr 1)
    (quotientCount modulusCount exponentIndex : BVExpr 6) (exponentBits : BVExpr 9)
    (accumulatorBank remainderBank : BVExpr 3) : BVExpr 64 :=
  modexpPackFields [(0,zeroExtend operation 62),(2,zeroExtend phase 62),
    (4,zeroExtend pendingBit 63),(5,zeroExtend quotientCount 58),
    (11,zeroExtend modulusCount 58),(17,zeroExtend exponentIndex 58),
    (23,zeroExtend exponentBits 55),(32,zeroExtend accumulatorBank 61),
    (35,zeroExtend remainderBank 61)]

def modexpAdvicePacked (done : BVExpr 1) (quotientCount modulusCount index : BVExpr 6)
    (remainderBank : BVExpr 3) : BVExpr 64 :=
  modexpPackFields [(0,zeroExtend done 63),(1,zeroExtend quotientCount 58),
    (7,zeroExtend modulusCount 58),(13,zeroExtend index 58),(19,zeroExtend remainderBank 61)]

def modexpOutputPacked (done : BVExpr 1) (kind : BVExpr 2)
    (wordCount index modulusWidth : BVExpr 6) (accumulatorBank : BVExpr 3) : BVExpr 64 :=
  modexpPackFields [(0,zeroExtend done 63),(1,zeroExtend kind 62),(3,zeroExtend wordCount 58),
    (9,zeroExtend index 58),(15,zeroExtend modulusWidth 58),(21,zeroExtend accumulatorBank 61)]

def modexpWordCount (length : BVExpr 11) : BVExpr 6 :=
  .extract 5 6 (.bin (zeroExtend length 1) .add (.const 31))

def modexpPadding (length : BVExpr 11) : BVExpr 5 :=
  rippleSubtract (.const 0) (.extract 0 5 length)

def modexpPreparedLength (role : BVExpr 2) (baseLength exponentLength modulusLength : BVExpr 11) : BVExpr 11 :=
  modexpSelect (anyBit role)
    (modexpSelect (unsignedLess role (.const 2)) exponentLength baseLength) modulusLength

/-- Funded payload 11, with structural narrow gas/length words at its receive port. -/
def modexpEngineBegin (empty : Bool) : Except String NamedCircuit := do
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 3)
  let baseLength : BVExpr 11 := .extract 0 11 (scalarInput 8)
  let exponentLength : BVExpr 11 := .extract 0 11 (scalarInput 9)
  let modulusLength : BVExpr 11 := if empty then .const 0 else .extract 0 11 (scalarInput 10)
  let relative := add64 (.const 96) (add64 (zeroExtend baseLength 53) (zeroExtend exponentLength 53))
  let available := scalarChoice (scalarLess relative (scalarInput 7))
    (scalarSubtract (scalarInput 7) relative) (.const 0)
  let valid := scalarChoice (scalarLess available (zeroExtend modulusLength 53))
    available (zeroExtend modulusLength 53)
  let address := scalarChoice (anyBit valid) (add64 (scalarInput 6) relative) (.const 0)
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 6) 1) .add (zeroExtend relative 1)
  let ordinary := [add64 (scalarInput 2) (.const 1),zeroExtend gas 32,
    zeroExtend baseLength 53,zeroExtend exponentLength 53,zeroExtend modulusLength 53,
    modexpResultPacked gas modulusLength,
    modexpPreparationPacked baseLength exponentLength modulusLength (.const 0) (.const 0) (.const 0),
    address,valid,add64 (.const 4096) (zeroExtend (modexpPadding modulusLength) 59)]
  let receives := #[#[constantWord 122] ++ laneInputs 0 3 ++ #[outputWord 1] ++ laneInputs 4 4 ++ laneOutputs 2 3]
  let guards := [carry (scalarInput 2)] ++ if empty then [] else
    [zeroExtend (.un .not (anyBit modulusLength)) 63,
      gated (anyBit valid) (zeroExtend (.extract 64 1 endpoint) 63)]
  let sends := if empty then #[#[constantWord 16,inputWord 0,inputWord 1,outputWord 0,
      constantWord 1,outputWord 1,constantWord 0,constantWord 0,constantWord 0]] else
    #[#[constantWord 134,inputWord 0,inputWord 1,outputWord 5,constantWord 0],
      #[constantWord 135,inputWord 0,inputWord 1,inputWord 2] ++ laneInputs 4 4 ++ #[outputWord 6],
      #[constantWord 17,inputWord 0,inputWord 2,outputWord 0,inputWord 4,inputWord 5,
        outputWord 7,inputWord 1,outputWord 9,outputWord 4,outputWord 8,constantWord 0]]
  modexpComponent (if empty then "native_modexp_empty_output" else "native_modexp_engine_begin")
    11 ordinary guards receives sends

/-- Preparation payload 8 followed by the actual copy completion clock. -/
def modexpPreparationCopyComplete : Except String NamedCircuit := do
  let packed := scalarInput 7
  let baseLength : BVExpr 11 := .extract 0 11 packed
  let exponentLength : BVExpr 11 := .extract 11 11 packed
  let modulusLength : BVExpr 11 := .extract 22 11 packed
  let stage : BVExpr 3 := .extract 33 3 packed
  let modulusWidth : BVExpr 6 := .extract 36 6 packed
  let exponentWidth : BVExpr 6 := .extract 42 6 packed
  let role : BVExpr 2 := .extract 1 2 stage
  let length := modexpPreparedLength role baseLength exponentLength modulusLength
  let ordinary := [modexpPreparationPacked baseLength exponentLength modulusLength stage modulusWidth exponentWidth,
    modexpPreparationPacked baseLength exponentLength modulusLength (.bin stage .add (.const 1)) modulusWidth exponentWidth,
    modexpNormalizationPacked (.const 0) role (modexpWordCount length) (.const 0) (.const 0) (.const 0)]
  let guards := [zeroExtend (.extract 0 1 stage) 63,
    zeroExtend (unsignedLess (.const 4) stage) 63,timestampGuard (scalarInput 2) (scalarInput 8)]
  modexpComponent "native_modexp_prepare_copy_complete" 9 ordinary guards
    #[#[constantWord 135] ++ laneInputs 0 7 ++ #[outputWord 0],
      #[constantWord 6,inputWord 0,inputWord 2,inputWord 8]]
    #[#[constantWord 135,inputWord 0,inputWord 1,inputWord 8] ++ laneInputs 3 4 ++ #[outputWord 1],
      #[constantWord 136,inputWord 0,inputWord 1,inputWord 8,inputWord 8,outputWord 2]]

/-- Swap inputs 15: cursor payload 5; left/right words 5–12; timestamps 13–14.
Center inputs 10: payload 5, one word 5–8 and its timestamp 9. Empty has 5. -/
def modexpNormalize (center empty : Bool) : Except String NamedCircuit := do
  let packed := scalarInput 4
  let role : BVExpr 2 := .extract 1 2 packed
  let count : BVExpr 6 := if empty then .const 0 else .extract 3 6 packed
  let index : BVExpr 6 := if empty then .const 0 else .extract 9 6 packed
  let highWidth : BVExpr 6 := if empty then .const 0 else .extract 15 6 packed
  let lowWidth : BVExpr 6 := if empty then .const 0 else .extract 21 6 packed
  let other := rippleSubtract (rippleSubtract count (.const 1)) index
  let bank : BVExpr 3 := rippleSubtract (.const 2) (zeroExtend role 1)
  let first := keccakSliceInputWord 5
  let second := if center then first else keccakSliceInputWord 9
  let nextIndex : BVExpr 6 := if empty then .const 0 else .bin index .add (.const 1)
  let nextHigh : BVExpr 6 := if empty then .const 0 else
    modexpSelect (.bin (.un .not (anyBit highWidth)) .and (anyBit first))
      (.bin other .add (.const 1)) highWidth
  let nextLow : BVExpr 6 := if empty || center then lowWidth else
    modexpSelect (anyBit second) (.bin index .add (.const 1)) lowWidth
  let done : BVExpr 1 := if empty || center then .const 1 else
    .un .not (unsignedLess (.shiftLeft nextIndex (.const (1 : BitVec 8))) count)
  let ordinary := [if empty then scalarInput 3 else add64 (scalarInput 3) (.const 1),
    zeroExtend (.append bank index rfl : BVExpr 9) 55,
    zeroExtend (.append bank other rfl : BVExpr 9) 55,
    modexpNormalizationPacked (.const 0) role count index highWidth lowWidth,
    modexpNormalizationPacked done role count nextIndex nextHigh nextLow]
  let guards := [zeroExtend (unsignedLess (.const 2) role) 63] ++
    if empty then [] else [carry (scalarInput 3),
      zeroExtend (.un .not (anyBit count)) 63,
      zeroExtend (.un .not (unsignedLess index count)) 63,
      zeroExtend (unsignedLess (.const 32) count) 63,
      if center then zeroExtend (anyBit (.bin index .xor other)) 63
        else zeroExtend (.un .not (unsignedLess index other)) 63,
      timestampGuard (scalarInput (if center then 9 else 13)) (scalarInput 3)] ++
      if center then [] else [timestampGuard (scalarInput 14) (scalarInput 3)]
  let oldCursor := #[constantWord 136] ++ laneInputs 0 4 ++ #[outputWord 3]
  let newCursor := #[constantWord 136,inputWord 0,inputWord 1,inputWord 2,outputWord 0,outputWord 4]
  let firstRecord := fun time value => memory 0 (inputWord 1) (outputWord 1) time value
  let secondRecord := fun time value => memory 0 (inputWord 1) (outputWord 2) time value
  let receives := #[oldCursor] ++ if empty then #[] else
    #[firstRecord (inputWord (if center then 9 else 13)) (laneInputs 5 4)] ++
      if center then #[] else #[secondRecord (inputWord 14) (laneInputs 9 4)]
  let sends := #[newCursor] ++ if empty then #[] else
    #[firstRecord (inputWord 3) (laneInputs (if center then 5 else 9) 4)] ++
      if center then #[] else #[secondRecord (inputWord 3) (laneInputs 5 4)]
  modexpComponent (if empty then "native_modexp_normalize_empty" else if center then
      "native_modexp_normalize_center" else "native_modexp_normalize_swap")
    (if empty then 5 else if center then 10 else 15) ordinary guards receives sends


inductive ModexpPreparedCase where
  | modulusZero | modulusOne | modulusGeneral | exponentZero | exponentPositive
  | baseZero | baseOne | baseSmall | baseReduce
  deriving BEq

/-- Inputs 0–7 are the preparation payload; 8 is the actual normalization
end clock, 9 its packed final cursor. Extra source timestamps/words and the
retained result carrier are present only in the cases that need them. -/
def modexpPrepared (kind : ModexpPreparedCase) : Except String NamedCircuit := do
  let role : Nat := if kind == .modulusZero || kind == .modulusOne || kind == .modulusGeneral then 0
    else if kind == .exponentZero || kind == .exponentPositive then 1 else 2
  let constantResult := kind == .modulusZero || kind == .modulusOne || kind == .exponentZero ||
    kind == .baseZero || kind == .baseOne
  let oneResult := kind == .exponentZero || kind == .baseOne
  let literalRead := kind == .modulusOne || kind == .baseOne
  let copiesInput := kind == .modulusGeneral || kind == .exponentPositive
  let copiesBase := kind == .baseSmall
  let copies := copiesInput || copiesBase
  let packed := scalarInput 7
  let baseLength : BVExpr 11 := .extract 0 11 packed
  let exponentLength : BVExpr 11 := .extract 11 11 packed
  let modulusLength : BVExpr 11 := .extract 22 11 packed
  let modulusWidth : BVExpr 6 := if role == 0 then .const 0 else .extract 36 6 packed
  let exponentWidth : BVExpr 6 := if role < 2 then .const 0 else .extract 42 6 packed
  let count := modexpWordCount (modexpPreparedLength (.const (.ofNat 2 role))
    baseLength exponentLength modulusLength)
  let highWidth : BVExpr 6 := .extract 15 6 (scalarInput 9)
  let lowWidth : BVExpr 6 := .extract 21 6 (scalarInput 9)
  let significant := modexpSelect (anyBit highWidth) highWidth lowWidth
  let nextLength : BVExpr 11 := if kind == .modulusGeneral then exponentLength else baseLength
  let relative := if kind == .modulusGeneral then add64 (.const 96) (zeroExtend baseLength 53) else (.const 96)
  let available := scalarChoice (scalarLess relative (scalarInput 6))
    (scalarSubtract (scalarInput 6) relative) (.const 0)
  let valid := scalarChoice (scalarLess available (zeroExtend nextLength 53))
    available (zeroExtend nextLength 53)
  let address := scalarChoice (anyBit valid) (add64 (scalarInput 5) relative) (.const 0)
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 5) 1) .add (zeroExtend relative 1)
  let resultGas : BVExpr 32 := if constantResult then .extract 0 32 (scalarInput (if literalRead then 11 else 10)) else .const 0
  let quotientCount : BVExpr 6 := if kind == .baseReduce then
    .bin (rippleSubtract significant modulusWidth) .add (.const 1) else .const 0
  let copyLength := if copiesBase then .shiftLeft (zeroExtend significant 58) (.const (5 : BitVec 8))
    else zeroExtend nextLength 53
  let ordinary := [add64 (scalarInput 8) (.const 1),
    modexpPreparationPacked baseLength exponentLength modulusLength (.const (.ofNat 3 (2*role+1))) modulusWidth exponentWidth,
    modexpNormalizationPacked (.const 1) (.const (.ofNat 2 role)) count
      (.shiftRight (.bin count .add (.const 1)) (.const (1 : BitVec 8))) highWidth lowWidth,
    zeroExtend significant 58,
    if copiesInput then modexpPreparationPacked baseLength exponentLength modulusLength
      (.const (if kind == .modulusGeneral then 2 else 4))
      (if kind == .modulusGeneral then significant else modulusWidth)
      (if kind == .exponentPositive then significant else exponentWidth) else .const 0,
    if copiesInput then address else .const 0,
    if copiesBase then copyLength else if copiesInput then valid else .const 0,
    if copiesBase then .const 14336 else if copiesInput then
      add64 (.const (if kind == .modulusGeneral then 2048 else 0))
        (zeroExtend (modexpPadding nextLength) 59) else .const 0,
    if constantResult then modexpResultPacked resultGas modulusLength else .const 0,
    if constantResult then modexpOutputPacked (.const 0) (.const (if oneResult then 1 else 0))
      (modexpWordCount modulusLength) (.const 0) (.const 0) (.const 0) else .const 0,
    if copiesBase || kind == .baseReduce then modexpModularPacked
      (.const (if copiesBase then 1 else 0)) (.const (if copiesBase then 3 else 1)) (.const 0)
      (if copiesBase then significant else quotientCount) modulusWidth exponentWidth (.const 0)
      (.const 7) (.const 7) else .const 0,
    if kind == .baseReduce then modexpAdvicePacked (.const 0) quotientCount modulusWidth
      (.const 0) (.const 7) else .const 0,
    if copies then copyLength else .const 0]
  let guards := [carry (scalarInput 8)] ++ (match kind with
    | .modulusZero | .exponentZero | .baseZero => [zeroExtend (anyBit significant) 63]
    | .modulusOne | .baseOne => [zeroExtend (anyBit (.bin significant .xor (.const 1))) 63,
        timestampGuard (scalarInput 10) (scalarInput 8)]
    | .modulusGeneral => [zeroExtend (.un .not (anyBit significant)) 63,
        zeroExtend (.un .not (.bin (unsignedLess (.const 1) significant) .or
          (anyBit (.bin (keccakSliceInputWord 10) .xor (.const 1))))) 63,
        timestampGuard (scalarInput 14) (scalarInput 8)]
    | .exponentPositive => [zeroExtend (.un .not (anyBit significant)) 63]
    | .baseSmall => [zeroExtend (.un .not (anyBit significant)) 63,
        zeroExtend (.un .not (unsignedLess significant modulusWidth)) 63]
    | .baseReduce => [zeroExtend (.un .not (anyBit significant)) 63,
        zeroExtend (unsignedLess significant modulusWidth) 63]) ++
    if copiesInput then [gated (anyBit valid) (zeroExtend (.extract 64 1 endpoint) 63)] else []
  let mut receives := #[#[constantWord 135] ++ laneInputs 0 7 ++ #[outputWord 1],
    #[constantWord 136,inputWord 0,inputWord 1,inputWord 2,inputWord 8,outputWord 2]]
  let mut sends := #[]
  if literalRead then
    let record := fun time => memory 0 (inputWord 1) (constantWord (if role == 0 then 128 else 0))
      time #[constantWord 1,constantWord 0,constantWord 0,constantWord 0]
    receives := receives.push (record (inputWord 10))
    sends := sends.push (record (inputWord 8))
  if kind == .modulusGeneral then
    let record := fun time => memory 0 (inputWord 1) (constantWord 128) time (laneInputs 10 4)
    receives := receives.push (record (inputWord 14))
    sends := sends.push (record (inputWord 8))
  if constantResult then
    receives := receives.push #[constantWord 134,inputWord 0,inputWord 1,outputWord 8,constantWord 0]
    sends := sends ++ #[#[constantWord 134,inputWord 0,inputWord 1,outputWord 8,outputWord 0],
      #[constantWord 140,inputWord 0,inputWord 1,outputWord 0,outputWord 0,outputWord 9]]
  if copiesInput then
    sends := sends.push (#[constantWord 135,inputWord 0,inputWord 1,inputWord 8] ++ laneInputs 3 4 ++ #[outputWord 4])
  if copies then
    sends := sends.push #[constantWord 17,inputWord 0,inputWord 8,outputWord 0,
      if copiesBase then constantWord 0 else inputWord 3,
      if copiesBase then inputWord 1 else inputWord 4,outputWord 5,inputWord 1,
      outputWord 7,outputWord 12,outputWord 6,constantWord 0]
  if copiesBase || kind == .baseReduce then
    sends := sends.push (#[constantWord 138,inputWord 0,inputWord 1,
      if copiesBase then inputWord 8 else outputWord 0] ++ Array.replicate 4 (constantWord 0) ++ #[outputWord 10])
  if kind == .baseReduce then
    sends := sends.push #[constantWord 139,inputWord 0,inputWord 1,outputWord 0,outputWord 0,outputWord 11]
  let inputs := if kind == .modulusGeneral then 15 else if literalRead then 12
    else if constantResult then 11 else 10
  let name := match kind with
    | .modulusZero => "modulus_zero" | .modulusOne => "modulus_one" | .modulusGeneral => "modulus_general"
    | .exponentZero => "exponent_zero" | .exponentPositive => "exponent_positive"
    | .baseZero => "base_zero" | .baseOne => "base_one" | .baseSmall => "base_small" | .baseReduce => "base_reduce"
  modexpComponent s!"native_modexp_prepared_{name}" inputs ordinary guards receives sends


/-- Output payload 5, old target word 5–8 and timestamp 9. The RAM source
case additionally has source word 10–13 and its timestamp 14. -/
def modexpOutputWord (body : Nat) : Except String NamedCircuit := do
  let packed := scalarInput 4
  let kind : BVExpr 2 := if body == 1 then .const 1 else if body == 2 then .const 2 else .extract 1 2 packed
  let count : BVExpr 6 := .extract 3 6 packed
  let index : BVExpr 6 := .extract 9 6 packed
  let modulusWidth : BVExpr 6 := .extract 15 6 packed
  let bank : BVExpr 3 := .extract 21 3 packed
  let sourceIndex := rippleSubtract (rippleSubtract count (.const 1)) index
  let nextIndex : BVExpr 6 := .bin index .add (.const 1)
  let done := .un .not (unsignedLess nextIndex count)
  let zeroAllowed := .bin (.un .not (anyBit kind)) .or
    (.bin (.bin (.un .not (anyBit (.bin kind .xor (.const 1)))) .and (anyBit sourceIndex)) .or
      (.bin (.un .not (anyBit (.bin kind .xor (.const 2)))) .and
        (.un .not (unsignedLess sourceIndex modulusWidth))))
  let ordinary := [add64 (scalarInput 3) (.const 1),
    modexpOutputPacked (.const 0) kind count index modulusWidth bank,
    modexpOutputPacked done kind count nextIndex modulusWidth bank,
    zeroExtend (.append (.const (5 : BitVec 3)) index rfl : BVExpr 9) 55,
    zeroExtend (.append bank sourceIndex rfl : BVExpr 9) 55]
  let guards := [carry (scalarInput 3),timestampGuard (scalarInput 9) (scalarInput 3),
    zeroExtend (.un .not (anyBit count)) 63,zeroExtend (unsignedLess (.const 32) count) 63,
    zeroExtend (.un .not (unsignedLess index count)) 63] ++
    (if body == 0 then [zeroExtend (unsignedLess (.const 2) kind) 63,
      zeroExtend (.un .not zeroAllowed) 63]
    else if body == 1 then [zeroExtend (anyBit sourceIndex) 63]
    else [zeroExtend (.un .not (unsignedLess sourceIndex modulusWidth)) 63,
      zeroExtend (.un .not (anyBit (.bin bank .xor (.const 5)))) 63,
      timestampGuard (scalarInput 14) (scalarInput 3)])
  let target := fun time value => memory 0 (inputWord 1) (outputWord 3) time value
  let source := fun time => memory 0 (inputWord 1) (outputWord 4) time (laneInputs 10 4)
  let value := if body == 0 then Array.replicate 4 (constantWord 0)
    else if body == 1 then #[constantWord 1,constantWord 0,constantWord 0,constantWord 0]
    else laneInputs 10 4
  modexpComponent (if body == 0 then "native_modexp_output_zero" else if body == 1 then
      "native_modexp_output_one" else "native_modexp_output_ram")
    (if body == 2 then 15 else 10) ordinary guards
    (#[#[constantWord 140] ++ laneInputs 0 4 ++ #[outputWord 1],target (inputWord 9) (laneInputs 5 4)] ++
      if body == 2 then #[source (inputWord 14)] else #[])
    (#[#[constantWord 140,inputWord 0,inputWord 1,inputWord 2,outputWord 0,outputWord 2],
      target (inputWord 3) value] ++ if body == 2 then #[source (inputWord 3)] else #[])

/-- Completed exponent payload 8 followed by the retained gas/size carrier. -/
def modexpOutputBegin : Except String NamedCircuit := do
  let packed := scalarInput 7
  let modulusWidth : BVExpr 6 := .extract 16 6 packed
  let bank : BVExpr 3 := .extract 22 3 packed
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 8)
  let length : BVExpr 11 := .extract 32 11 (scalarInput 8)
  let ordinary := [modexpExponentPacked (.const 0) (.const 0) (.const 0) modulusWidth bank,
    modexpResultPacked gas length,modexpOutputPacked (.const 0) (.const 2)
      (modexpWordCount length) (.const 0) modulusWidth bank]
  modexpComponent "native_modexp_output_begin" 9 ordinary
    [borrow (scalarInput 2) (.const 1),zeroExtend (.un .not (anyBit length)) 63]
    #[#[constantWord 137,inputWord 0,inputWord 1,inputWord 2] ++
      Array.replicate 4 (constantWord 0) ++ #[outputWord 0],
      #[constantWord 134,inputWord 0,inputWord 1,outputWord 1,constantWord 0]]
    #[#[constantWord 134,inputWord 0,inputWord 1,outputWord 1,inputWord 2],
      #[constantWord 140,inputWord 0,inputWord 1,inputWord 2,inputWord 2,outputWord 2]]

/-- Finished output payload 5 followed by the retained gas/size carrier. -/
def modexpOutputComplete : Except String NamedCircuit := do
  let packed := scalarInput 4
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 5)
  let length : BVExpr 11 := .extract 32 11 (scalarInput 5)
  let count := modexpWordCount length
  let ordinary := [zeroExtend gas 32,zeroExtend length 53,modexpResultPacked gas length,
    modexpOutputPacked (.const 1) (.extract 1 2 packed) count count
      (.extract 15 6 packed) (.extract 21 3 packed),
    add64 (.const 10240) (zeroExtend (modexpPadding length) 59)]
  modexpComponent "native_modexp_output_complete" 6 ordinary
    [zeroExtend (.un .not (anyBit length)) 63,timestampGuard (scalarInput 2) (scalarInput 3)]
    #[#[constantWord 134,inputWord 0,inputWord 1,outputWord 2,inputWord 2],
      #[constantWord 140] ++ laneInputs 0 4 ++ #[outputWord 3]]
    #[#[constantWord 16,inputWord 0,inputWord 1,inputWord 3,constantWord 1,outputWord 0,
      inputWord 1,outputWord 4,outputWord 1]]


/-- Nonzero leading exponent word. A one-hot power of two and one genuine
full-product receipt force zero high half and a set low MSB. Together they
uniquely determine the leading-zero shift without a Boolean barrel shifter.
Inputs 13–17 add shift advice and four aligned-word hints; its top bit is
structurally one at the actual result receipt, not separately pinned. -/
def modexpExponentNativeHead : Except String NamedCircuit := do
  let packed := scalarInput 7
  let index : BVExpr 6 := .extract 1 6 packed
  let modulusWidth : BVExpr 6 := .extract 16 6 packed
  let shift : BVExpr 8 := .extract 0 8 (scalarInput 13)
  let mut indicators : Array (BVExpr 1) := #[.const 1]
  for bit in [:8] do
    let selector : BVExpr 1 := .extract bit 1 shift
    let yes := indicators.map (fun indicator => BVExpr.bin indicator .and selector)
    let no := (indicators.zip yes).map (fun pair => BVExpr.bin pair.1 .xor pair.2)
    indicators := no ++ yes
  let factor : BVExpr 256 := (List.range 256).foldl (fun word position =>
    .bin word .xor (.un (.rotateLeft position) (zeroExtend (indicators.getD position (.const 0)) 255))) (.const 0)
  let aligned : BVExpr 256 := .append (.const (1 : BitVec 1))
    (.extract 0 255 (keccakSliceInputWord 14)) rfl
  let ordinary := [add64 (scalarInput 2) (.const 1),
    modexpExponentPacked (.const 1) index (.const 0) modulusWidth (.const 7),
    modexpExponentPacked (.const 0) index (zeroExtend (.un .not shift) 1) modulusWidth (.const 7),
    zeroExtend (.append (.const (1 : BitVec 3)) index rfl : BVExpr 9) 55] ++
    wordLimbs (.shiftLeft aligned (.const (1 : BitVec 8))) ++ wordLimbs factor ++ wordLimbs aligned
  let record := fun time => memory 0 (inputWord 1) (outputWord 3) time (laneInputs 8 4)
  modexpComponent "native_modexp_exponent_head" 18 ordinary
    [carry (scalarInput 2),timestampGuard (scalarInput 12) (scalarInput 2),
      zeroExtend (unsignedLess (.const 31) index) 63]
    #[#[constantWord 137,inputWord 0,inputWord 1,inputWord 2] ++
      Array.replicate 4 (constantWord 0) ++ #[outputWord 1],record (inputWord 12)]
    #[#[constantWord 137,inputWord 0,inputWord 1,outputWord 0] ++ laneOutputs 4 4 ++ #[outputWord 2],record (inputWord 2)]
    #[⟨"integer_mul256_wide",laneInputs 8 4 ++ laneOutputs 8 4,
      laneOutputs 12 4 ++ Array.replicate 4 (constantWord 0)⟩]

/-- Exhausted exponent payload 8, the next complete word 8–11 and timestamp 12.
Zero next words still contribute all 256 exponent bits. -/
def modexpExponentLoad : Except String NamedCircuit := do
  let packed := scalarInput 7
  let index : BVExpr 6 := .extract 1 6 packed
  let modulusWidth : BVExpr 6 := .extract 16 6 packed
  let bank : BVExpr 3 := .extract 22 3 packed
  let nextIndex := rippleSubtract index (.const 1)
  let ordinary := [add64 (scalarInput 2) (.const 1),
    modexpExponentPacked (.const 0) index (.const 0) modulusWidth bank,
    modexpExponentPacked (.const 0) nextIndex (.const 256) modulusWidth bank,
    zeroExtend (.append (.const (1 : BitVec 3)) nextIndex rfl : BVExpr 9) 55] ++ wordLimbs (keccakSliceInputWord 8)
  let record := fun time => memory 0 (inputWord 1) (outputWord 3) time (laneInputs 8 4)
  modexpComponent "native_modexp_exponent_load" 13 ordinary
    [carry (scalarInput 2),timestampGuard (scalarInput 12) (scalarInput 2),
      zeroExtend (unsignedLess (.const 31) index) 63,zeroExtend (.un .not (anyBit index)) 63]
    #[#[constantWord 137,inputWord 0,inputWord 1,inputWord 2] ++
      Array.replicate 4 (constantWord 0) ++ #[outputWord 1],record (inputWord 12)]
    #[#[constantWord 137,inputWord 0,inputWord 1,outputWord 0] ++ laneOutputs 4 4 ++ #[outputWord 2],
      record (inputWord 2)]

/-- Exponent payload 8. The actual next exponent bit selects only the saved
post-square continuation; every bit performs its required square. -/
def modexpExponentBit : Except String NamedCircuit := do
  let packed := scalarInput 7
  let index : BVExpr 6 := .extract 1 6 packed
  let bits : BVExpr 9 := .extract 7 9 packed
  let modulusWidth : BVExpr 6 := .extract 16 6 packed
  let bank : BVExpr 3 := .extract 22 3 packed
  let word := keccakSliceInputWord 3
  let remainderBank := modexpSelect (anyBit bank) (.const 0) (.const 4)
  let ordinary := [modexpExponentPacked (.const 0) index bits modulusWidth bank,
    modexpModularPacked (.const 2) (.const 0) (.extract 255 1 word)
      modulusWidth modulusWidth index (rippleSubtract bits (.const 1)) bank remainderBank,
    zeroExtend modulusWidth 58,zeroExtend bank 61] ++
    wordLimbs (.shiftLeft word (.const (1 : BitVec 8)))
  let validBank := .bin (.un .not (anyBit bank)) .or
    (.bin (.un .not (anyBit (.bin bank .xor (.const 4)))) .or
      (.un .not (anyBit (.bin bank .xor (.const 7)))))
  modexpComponent "native_modexp_exponent_bit" 8 ordinary
    [borrow (scalarInput 2) (.const 1),zeroExtend (.un .not (anyBit bits)) 63,
      zeroExtend (unsignedLess (.const 256) bits) 63,zeroExtend (.un .not validBank) 63]
    #[#[constantWord 137] ++ laneInputs 0 7 ++ #[outputWord 0]]
    #[#[constantWord 123,inputWord 0,inputWord 1,inputWord 2,outputWord 2,
      outputWord 3,outputWord 3,constantWord 5],
      #[constantWord 138,inputWord 0,inputWord 1,inputWord 2] ++ laneOutputs 4 4 ++ #[outputWord 1]]

/-- Both writes use 23 inputs: payload 5, new Q/R words, old Q/R words and
timestamps. Single-bank tail cases use 14: payload 5, new/old word, timestamp. -/
def modexpAdviceWord (body : Nat) : Except String NamedCircuit := do
  let packed := scalarInput 4
  let quotientCount : BVExpr 6 := .extract 1 6 packed
  let modulusCount : BVExpr 6 := .extract 7 6 packed
  let index : BVExpr 6 := .extract 13 6 packed
  let bank : BVExpr 3 := .extract 19 3 packed
  let maximum := modexpSelect (unsignedLess quotientCount modulusCount) modulusCount quotientCount
  let nextIndex : BVExpr 6 := .bin index .add (.const 1)
  let done := .un .not (unsignedLess nextIndex maximum)
  let ordinary := [add64 (scalarInput 3) (.const 1),
    zeroExtend (.append (.const (3 : BitVec 3)) index rfl : BVExpr 9) 55,
    zeroExtend (.append bank index rfl : BVExpr 9) 55,
    modexpAdvicePacked (.const 0) quotientCount modulusCount index bank,
    modexpAdvicePacked done quotientCount modulusCount nextIndex bank]
  let guards := [carry (scalarInput 3),zeroExtend (.un .not (anyBit quotientCount)) 63,
    zeroExtend (.un .not (anyBit modulusCount)) 63,
    zeroExtend (unsignedLess (.const 32) quotientCount) 63,
    zeroExtend (unsignedLess (.const 32) modulusCount) 63,
    zeroExtend (.un .not (anyBit (.bin bank .xor (.const 3)))) 63] ++
    (if body != 2 then [zeroExtend (.un .not (unsignedLess index quotientCount)) 63]
      else [zeroExtend (unsignedLess index quotientCount) 63]) ++
    (if body != 1 then [zeroExtend (.un .not (unsignedLess index modulusCount)) 63]
      else [zeroExtend (unsignedLess index modulusCount) 63]) ++
    (if body == 0 then [timestampGuard (scalarInput 21) (scalarInput 3),
      timestampGuard (scalarInput 22) (scalarInput 3)]
      else [timestampGuard (scalarInput 13) (scalarInput 3)])
  let mut receives := #[#[constantWord 139] ++ laneInputs 0 4 ++ #[outputWord 3]]
  let mut sends := #[#[constantWord 139,inputWord 0,inputWord 1,inputWord 2,outputWord 0,outputWord 4]]
  if body != 2 then
    let record := fun time value => memory 0 (inputWord 1) (outputWord 1) time value
    receives := receives.push (record (inputWord (if body == 0 then 21 else 13))
      (laneInputs (if body == 0 then 13 else 9) 4))
    sends := sends.push (record (inputWord 3) (laneInputs 5 4))
  if body != 1 then
    let record := fun time value => memory 0 (inputWord 1) (outputWord 2) time value
    receives := receives.push (record (inputWord (if body == 0 then 22 else 13))
      (laneInputs (if body == 0 then 17 else 9) 4))
    sends := sends.push (record (inputWord 3) (laneInputs (if body == 0 then 9 else 5) 4))
  modexpComponent (if body == 0 then "native_modexp_advice_both" else if body == 1 then
      "native_modexp_advice_quotient" else "native_modexp_advice_remainder")
    (if body == 0 then 23 else 14) ordinary guards receives sends


/-- Modular continuation payload 8 followed by an actual subprogram end clock. -/
def modexpInitialCopyComplete : Except String NamedCircuit := do
  let packed := scalarInput 7
  let baseWidth : BVExpr 6 := .extract 5 6 packed
  let modulusWidth : BVExpr 6 := .extract 11 6 packed
  let exponentWidth : BVExpr 6 := .extract 17 6 packed
  let ordinary := [modexpModularPacked (.const 1) (.const 3) (.const 0)
      baseWidth modulusWidth exponentWidth (.const 0) (.const 7) (.const 7),
    modexpExponentPacked (.const 1) (rippleSubtract exponentWidth (.const 1))
      (.const 0) modulusWidth (.const 7)]
  modexpComponent "native_modexp_initial_copy_complete" 9 ordinary
    [timestampGuard (scalarInput 2) (scalarInput 8),zeroExtend (.un .not (anyBit exponentWidth)) 63]
    #[#[constantWord 138] ++ laneInputs 0 3 ++ Array.replicate 4 (constantWord 0) ++ #[outputWord 0],
      #[constantWord 6,inputWord 0,inputWord 2,inputWord 8]]
    #[#[constantWord 137,inputWord 0,inputWord 1,inputWord 8] ++
      Array.replicate 4 (constantWord 0) ++ #[outputWord 1]]

/-- Join the actual full numerator product before preparing Q/R advice. -/
def modexpNumeratorComplete : Except String NamedCircuit := do
  let packed := scalarInput 7
  let multiplying : BVExpr 1 := .extract 0 1 packed
  let operation : BVExpr 2 := .bin (.const 2) .xor (zeroExtend multiplying 1)
  let pending : BVExpr 1 := modexpSelect multiplying (.const 0) (.extract 4 1 packed)
  let modulusWidth : BVExpr 6 := .extract 11 6 packed
  let exponentIndex : BVExpr 6 := .extract 17 6 packed
  let exponentBits : BVExpr 9 := .extract 23 9 packed
  let bank : BVExpr 3 := .extract 32 3 packed
  let remainderBank := modexpSelect (anyBit bank) (.const 0) (.const 4)
  let ordinary := [modexpModularPacked operation (.const 0) pending modulusWidth modulusWidth
      exponentIndex exponentBits bank remainderBank,
    modexpModularPacked operation (.const 1) pending modulusWidth modulusWidth
      exponentIndex exponentBits bank remainderBank,
    modexpAdvicePacked (.const 0) modulusWidth modulusWidth (.const 0) remainderBank,
    zeroExtend modulusWidth 58,zeroExtend bank 61,
    zeroExtend (modexpSelect multiplying (.const 7) bank) 61]
  modexpComponent "native_modexp_numerator_complete" 9 ordinary
    [timestampGuard (scalarInput 2) (scalarInput 8)]
    #[#[constantWord 138] ++ laneInputs 0 7 ++ #[outputWord 0],
      #[constantWord 125,inputWord 0,inputWord 1,inputWord 2,outputWord 3,
        outputWord 4,outputWord 5,constantWord 5,inputWord 8]]
    #[#[constantWord 138,inputWord 0,inputWord 1,inputWord 8] ++ laneInputs 3 4 ++ #[outputWord 1],
      #[constantWord 139,inputWord 0,inputWord 1,inputWord 8,inputWord 8,outputWord 2]]

/-- Join the complete actual advice-write cursor, then request the exact
Q·M product/certificate. The actual end clock is input 8. -/
def modexpAdviceComplete (initial : Bool) : Except String NamedCircuit := do
  let packed := scalarInput 7
  let operation : BVExpr 2 := if initial then .const 0 else
    .bin (.const 2) .xor (zeroExtend (.extract 0 1 packed) 1)
  let pending : BVExpr 1 := if initial then .const 0 else
    modexpSelect (.extract 0 1 packed) (.const 0) (.extract 4 1 packed)
  let modulusWidth : BVExpr 6 := .extract 11 6 packed
  let quotientWidth : BVExpr 6 := if initial then .extract 5 6 packed else modulusWidth
  let exponentIndex : BVExpr 6 := .extract 17 6 packed
  let exponentBits : BVExpr 9 := if initial then .const 0 else .extract 23 9 packed
  let bank : BVExpr 3 := if initial then .const 7 else .extract 32 3 packed
  let remainderBank : BVExpr 3 := if initial then .const 7 else
    modexpSelect (anyBit bank) (.const 0) (.const 4)
  let maximum := modexpSelect (unsignedLess quotientWidth modulusWidth) modulusWidth quotientWidth
  let ordinary := [modexpModularPacked operation (.const 1) pending quotientWidth modulusWidth
      exponentIndex exponentBits bank remainderBank,
    modexpModularPacked operation (.const 2) pending quotientWidth modulusWidth
      exponentIndex exponentBits bank remainderBank,
    modexpAdvicePacked (.const 1) quotientWidth modulusWidth maximum remainderBank,
    zeroExtend quotientWidth 58,zeroExtend modulusWidth 58,zeroExtend remainderBank 61]
  let savedWords := if initial then Array.replicate 4 (constantWord 0) else laneInputs 3 4
  let mut sends := #[#[constantWord 138,inputWord 0,inputWord 1,inputWord 8] ++ savedWords ++ #[outputWord 1]]
  if initial then
    sends := sends ++ #[#[constantWord 129,inputWord 0,inputWord 1,inputWord 8,
        outputWord 3,outputWord 4,constantWord 3,constantWord 2,constantWord 6],
      #[constantWord 132,inputWord 0,inputWord 1,inputWord 8,outputWord 3,outputWord 4,
        constantWord 0,constantWord 3,constantWord 2,constantWord 7,constantWord 6]]
  else
    sends := sends ++ #[#[constantWord 123,inputWord 0,inputWord 1,inputWord 8,
        outputWord 4,constantWord 3,constantWord 2,constantWord 6],
      #[constantWord 126,inputWord 0,inputWord 1,inputWord 8,outputWord 4,
        constantWord 5,constantWord 3,constantWord 2,outputWord 5,constantWord 6]]
  modexpComponent (if initial then "native_modexp_initial_advice_complete" else "native_modexp_advice_complete")
    9 ordinary [timestampGuard (scalarInput 2) (scalarInput 8)]
    #[#[constantWord 138] ++ laneInputs 0 3 ++ savedWords ++ #[outputWord 0],
      #[constantWord 139,inputWord 0,inputWord 1,inputWord 2,inputWord 8,outputWord 2]] sends

/-- Modes: initial reduction, completed zero-bit square/multiply, or a
one-bit square which must perform its additional base multiplication. -/
def modexpCertificateComplete (mode : Nat) : Except String NamedCircuit := do
  let initial := mode == 0
  let multiplyNext := mode == 2
  let packed := scalarInput 7
  let operation : BVExpr 2 := if initial then .const 0 else if multiplyNext then .const 2 else
    .bin (.const 2) .xor (zeroExtend (.extract 0 1 packed) 1)
  let modulusWidth : BVExpr 6 := .extract 11 6 packed
  let quotientWidth : BVExpr 6 := if initial then .extract 5 6 packed else modulusWidth
  let exponentIndex : BVExpr 6 := .extract 17 6 packed
  let exponentBits : BVExpr 9 := if initial then .const 0 else .extract 23 9 packed
  let bank : BVExpr 3 := if initial then .const 7 else .extract 32 3 packed
  let remainderBank : BVExpr 3 := if initial then .const 7 else
    modexpSelect (anyBit bank) (.const 0) (.const 4)
  let nextRemainderBank := modexpSelect (anyBit remainderBank) (.const 0) (.const 4)
  let ordinary := [modexpModularPacked operation (.const 2) (.const (if multiplyNext then 1 else 0))
      quotientWidth modulusWidth exponentIndex exponentBits bank remainderBank,
    if multiplyNext then modexpModularPacked (.const 3) (.const 0) (.const 0)
      modulusWidth modulusWidth exponentIndex exponentBits remainderBank nextRemainderBank
    else modexpExponentPacked (.const (if initial then 1 else 0))
      (if initial then rippleSubtract exponentIndex (.const 1) else exponentIndex)
      exponentBits modulusWidth remainderBank,
    zeroExtend modulusWidth 58,zeroExtend quotientWidth 58,zeroExtend remainderBank 61]
  let savedWords := if initial then Array.replicate 4 (constantWord 0) else laneInputs 3 4
  let completion := if initial then
    #[constantWord 133,inputWord 0,inputWord 1,inputWord 2,outputWord 2,
      constantWord 0,constantWord 3,constantWord 2,constantWord 7,constantWord 6,inputWord 8,outputWord 3]
    else #[constantWord 128,inputWord 0,inputWord 1,inputWord 2,outputWord 2,
      constantWord 5,constantWord 3,constantWord 2,outputWord 4,constantWord 6,inputWord 8]
  let sends := if multiplyNext then
    #[#[constantWord 123,inputWord 0,inputWord 1,inputWord 8,outputWord 2,outputWord 4,
        constantWord 7,constantWord 5],
      #[constantWord 138,inputWord 0,inputWord 1,inputWord 8] ++ savedWords ++ #[outputWord 1]]
    else #[#[constantWord 137,inputWord 0,inputWord 1,inputWord 8] ++ savedWords ++ #[outputWord 1]]
  modexpComponent (if initial then "native_modexp_initial_certificate_complete" else if multiplyNext then
      "native_modexp_square_multiply" else "native_modexp_certificate_complete") 9 ordinary
    ([timestampGuard (scalarInput 2) (scalarInput 8)] ++
      if initial then [zeroExtend (.un .not (anyBit exponentIndex)) 63] else [])
    #[#[constantWord 138] ++ laneInputs 0 3 ++ savedWords ++ #[outputWord 0],completion] sends

def modexpEngineComponents : Except String (Array NamedCircuit) := do
  let mut components := #[← modexpEngineBegin true,← modexpEngineBegin false,
    ← modexpPreparationCopyComplete,← modexpNormalize false true,
    ← modexpNormalize true false,← modexpNormalize false false]
  for kind in [ModexpPreparedCase.modulusZero,.modulusOne,.modulusGeneral,.exponentZero,
      .exponentPositive,.baseZero,.baseOne,.baseSmall,.baseReduce] do
    components := components.push (← modexpPrepared kind)
  components := components ++ #[← modexpInitialCopyComplete,
    ← modexpExponentNativeHead,← modexpExponentLoad,← modexpExponentBit,
    ← modexpNumeratorComplete,← modexpAdviceWord 0,← modexpAdviceWord 1,← modexpAdviceWord 2,
    ← modexpAdviceComplete true,← modexpAdviceComplete false,
    ← modexpCertificateComplete 0,← modexpCertificateComplete 1,← modexpCertificateComplete 2,
    ← modexpOutputBegin,← modexpOutputWord 0,← modexpOutputWord 1,← modexpOutputWord 2,
    ← modexpOutputComplete]
  return components

end ZkEvm.Circuit
