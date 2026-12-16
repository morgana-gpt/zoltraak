import ZkEvm.Circuit.Integers

/-! Ordinary DIV/MOD/SDIV/SMOD use the existing checked divrem callees.
Quotient/remainder share each width/sign family; a literal zero divisor
bypasses the integer helper and the irrelevant numerator. Actual source failure
performs no integer call; a separate pooled completion handles an undefined
successor and enters the existing shared fault component. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def divisionInputWord (first : Nat) : BVExpr 256 :=
  .append (scalarInput (first+3)) (.append (scalarInput (first+2))
    (.append (scalarInput (first+1)) (scalarInput first) rfl) rfl) rfl

def divisionChoose {width : Nat} (condition : BVExpr 1)
    (yes no : BVExpr width) : BVExpr width :=
  .bin no .xor (.bin (.bin yes .xor no) .and (.replicate width condition (by omega)))

/-- Conditional two's complement: (value XOR mask)+negative. Magnitudes
are unsigned, including2^63/2^255 for the signed minimum. -/
def divisionConditionalNegate {width : Nat} (value : BVExpr width)
    (negative : BVExpr 1) : BVExpr width :=
  (rippleAdd (.bin value .xor (.replicate width negative (by omega))) (.const 0) negative).1

/-- Inputs0…7 are hot control;8…11 code;12…15 numerator(top);
16…19 divisor(lower);20/21/22 prior top/lower/code timestamps;
23 reserved former next-dispatch guess;24 paid memory;25 operation choice.
Bit1 selects remainder. Signedness is static except in nextFault, where
bit0 chooses signed/unsigned. Narrow26/27 are magnitudeq/r; general26…29
and30…33 are magnitudeq4/r4. The source opcode is canonical at its port. -/
def divisionOpcode (signed narrow : Bool) (nextFault : Bool := false)
    (divisorBucket : Option (Fin 4) := none) :
    Except String NamedCircuit := do
  if nextFault && narrow then throw "completed-next-fault requires general256 operands"
  if divisorBucket.isSome && (narrow || nextFault) then throw "divisor buckets require a normal wide component"
  if !narrow && !nextFault && divisorBucket.isNone then throw "normal wide division requires a divisor bucket"
  let remainder : BVExpr 1 := .extract 1 1 (scalarInput 25)
  let signedEnabled : BVExpr 1 := if nextFault then .extract 0 1 (scalarInput 25)
    else .const (if signed then 1 else 0)
  let canonicalOperand := fun first => if narrow then
      let low := scalarInput first
      let sign : BVExpr 1 := if signed then .extract 63 1 low else .const 0
      BVExpr.append (.replicate 192 sign rfl) low rfl
    else divisionInputWord first
  let numerator := canonicalOperand 12
  let divisor := canonicalOperand 16
  let numeratorNegative := BVExpr.bin signedEnabled .and (.extract 255 1 numerator)
  let divisorNegative := BVExpr.bin signedEnabled .and (.extract 255 1 divisor)
  let numeratorMagnitude := if narrow then zeroExtend
      (divisionConditionalNegate (scalarInput 12) numeratorNegative) 192
    else divisionConditionalNegate numerator numeratorNegative
  let divisorMagnitude := if narrow then zeroExtend
      (divisionConditionalNegate (scalarInput 16) divisorNegative) 192
    else divisionConditionalNegate divisor divisorNegative
  let quotient := if narrow then zeroExtend (scalarInput 26) 192 else divisionInputWord 26
  let residue := if narrow then zeroExtend (scalarInput 27) 192 else divisionInputWord 30
  let magnitude := divisionChoose remainder residue quotient
  let resultNegative := BVExpr.bin numeratorNegative .xor
    (.bin (.un .not remainder) .and divisorNegative)
  -- Never sign-extend the64-bit result: min64/(-1) is POSITIVE2^63.
  -- Only a genuinely negative nonzero magnitude fills the upper192 bits.
  let result := if narrow then
      let lowMagnitude : BVExpr 64 := .extract 0 64 magnitude
      let highSign := BVExpr.bin resultNegative .and (anyBit lowMagnitude)
      BVExpr.append (.replicate 192 highSign rfl)
        (divisionConditionalNegate lowMagnitude resultNegative) rfl
    else divisionConditionalNegate magnitude resultNegative
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 5)
  let height : BVExpr 11 := .extract 0 11 (scalarInput 6)
  let nextHeight : BVExpr 11 := rippleSubtract height (.const 1)
  let lowerIndex : BVExpr 11 := rippleSubtract height (.const 2)
  let codeIsActive := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated codeIsActive (instructionByte (divisionInputWord 8) (scalarInput 4))
  let opcode := BVExpr.bin (.const 4 : BVExpr 64) .or
    (.bin (zeroExtend signedEnabled 63) .or
      (.shiftLeft (zeroExtend remainder 63) (.const (1 : BitVec 8))))
  let ordinary := wordLimbs numerator ++ wordLimbs divisor ++
    wordLimbs numeratorMagnitude ++ wordLimbs divisorMagnitude ++ wordLimbs result ++ [
    add64 (scalarInput 3) (.const 1),add64 (scalarInput 4) (.const 1),
    zeroExtend (rippleSubtract gas (.const 5)) 32,zeroExtend nextHeight 53,
    zeroExtend nextHeight 53,zeroExtend lowerIndex 53,
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend codeIsActive 63,opcode,zeroExtend gas 32,zeroExtend height 53]
  let bucketGuards := match divisorBucket with
    | none => []
    | some bucket =>
      [zeroExtend (.un .not (anyBit (.extract (64*bucket.val) 64 divisorMagnitude))) 63] ++
      (List.range (3-bucket.val)).map (fun word =>
        .extract (64*(bucket.val+1+word)) 64 divisorMagnitude)
  let guards := bucketGuards ++ [zeroExtend (unsignedLess gas (.const 5)) 63,
    zeroExtend (unsignedLess height (.const 2)) 63,
    zeroExtend (unsignedLess (.const 1024) height) 63,
    carry (scalarInput 3),carry (scalarInput 4),borrow (scalarInput 3) (.const 1),
    timestampGuard (scalarInput 20) (scalarInput 3),
    timestampGuard (scalarInput 21) (scalarInput 3),
    gated codeIsActive (timestampGuard (scalarInput 22) (scalarInput 3))] ++
    (if nextFault then [zeroExtend (opcodeDefined fetched) 63] else [])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := if nextFault then opcodeFamilyComponentName #[0x04,0x05,0x06,0x07] "next_fault" else
      opcodeFamilyComponentName (if signed then #[0x05,0x07] else #[0x04,0x06])
        (s!"{if signed then "signed" else "unsigned"}_" ++
          (match divisorBucket with | none => "64" | some bucket => s!"bucket_{bucket.val+1}"))
    circuit := ← lower (Array.replicate (if narrow then 28 else 34) 64) expression
    receives := #[control (outputWord 29) (inputWord 3) (inputWord 4)
        (outputWord 30) (outputWord 31) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 24) (inputWord 20) (laneOutputs 0 4),
      memory 3 (inputWord 1) (outputWord 25) (inputWord 21) (laneOutputs 4 4),
      memory 5 (inputWord 2) (outputWord 26) (inputWord 22) (laneInputs 8 4)]
    sends := #[control (if nextFault then constantWord 65536 else outputWord 27)
        (outputWord 20) (outputWord 21) (if nextFault then constantWord 0 else outputWord 22)
        (outputWord 23) (inputWord 24),
      memory 3 (inputWord 1) (outputWord 24) (inputWord 3) (laneOutputs 0 4),
      memory 3 (inputWord 1) (outputWord 25) (inputWord 3) (laneOutputs 16 4),
      memory 5 (inputWord 2) (outputWord 26)
        (.select 28 (inputWord 3) (inputWord 22)) (laneInputs 8 4)]
    calls := #[{
      callee := if narrow then "integer_divrem64" else
        match divisorBucket with
        | none => "integer_divrem256"
        | some bucket => s!"integer_divrem256_bucket_{bucket.val+1}"
      arguments := if narrow then #[outputWord 8,outputWord 12] else laneOutputs 8 8
      results := laneInputs 26 (if narrow then 2 else 8) }]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Source-abort inputs are hot0…7,paidWords8,familyChoice9. Failed gas/
stack conditions access neither operands nor code and invoke no integer
callee. PC,height and paid memory remain unchanged, with zero gas. -/
def divisionSourceFault : Except String NamedCircuit := do
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 5)
  let height : BVExpr 11 := .extract 0 11 (scalarInput 6)
  let failed := BVExpr.bin (unsignedLess gas (.const 5)) .or
    (.bin (unsignedLess height (.const 2)) .or (unsignedLess (.const 1024) height))
  let ordinary := [add64 (scalarInput 3) (.const 1),zeroExtend gas 32,zeroExtend height 53,
    .bin (.const 4 : BVExpr 64) .or (zeroExtend (.extract 0 2 (scalarInput 9)) 62)]
  let guards := [carry (scalarInput 3),borrow (scalarInput 3) (.const 1),
    zeroExtend (.un .not failed) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := opcodeFamilyComponentName #[0x04,0x05,0x06,0x07] "source_fault"
    circuit := ← lower (Array.replicate 10 64) expression
    receives := #[control (outputWord 3) (inputWord 3) (inputWord 4)
      (outputWord 1) (outputWord 2) (inputWord 8)]
    sends := #[control (constantWord 65536) (outputWord 0) (inputWord 4)
      (constantWord 0) (outputWord 2) (inputWord 8)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- A zero divisor makes the numerator irrelevant for all four operations.
Inputs0…7 hot;8…11 code;12 divisor timestamp;13 code timestamp;
14 reserved former next guess;15 paid memory;16 family choice. No popped
numerator record or integer receipt is required. Undefined successors use
the separate completed-next-fault conformation. -/
def divisionZeroDivisor : Except String NamedCircuit := do
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 5)
  let height : BVExpr 11 := .extract 0 11 (scalarInput 6)
  let codeIsActive := codeActive (scalarInput 4) (scalarInput 7)
  let fetched := gated codeIsActive (instructionByte (divisionInputWord 8) (scalarInput 4))
  let ordinary := [add64 (scalarInput 3) (.const 1),add64 (scalarInput 4) (.const 1),
    zeroExtend (rippleSubtract gas (.const 5)) 32,
    zeroExtend (rippleSubtract height (.const 1)) 53,
    zeroExtend (rippleSubtract height (.const 2)) 53,
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,zeroExtend codeIsActive 63,
    .bin (.const 4 : BVExpr 64) .or (zeroExtend (.extract 0 2 (scalarInput 16)) 62),
    zeroExtend gas 32,zeroExtend height 53]
  let guards := [zeroExtend (unsignedLess gas (.const 5)) 63,
    zeroExtend (unsignedLess height (.const 2)) 63,
    zeroExtend (unsignedLess (.const 1024) height) 63,
    carry (scalarInput 3),carry (scalarInput 4),borrow (scalarInput 3) (.const 1),
    timestampGuard (scalarInput 12) (scalarInput 3),
    gated codeIsActive (timestampGuard (scalarInput 13) (scalarInput 3)),
    zeroExtend (.un .not (opcodeDefined fetched)) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zeros := Array.replicate 4 (constantWord 0)
  return {
    name := opcodeFamilyComponentName #[0x04,0x05,0x06,0x07] "zero"
    circuit := ← lower (Array.replicate 17 64) expression
    receives := #[control (outputWord 8) (inputWord 3) (inputWord 4)
      (outputWord 9) (outputWord 10) (inputWord 15),
      memory 3 (inputWord 1) (outputWord 4) (inputWord 12) zeros,
      memory 5 (inputWord 2) (outputWord 5) (inputWord 13) (laneInputs 8 4)]
    sends := #[control (outputWord 6) (outputWord 0) (outputWord 1)
      (outputWord 2) (outputWord 3) (inputWord 15),
      memory 3 (inputWord 1) (outputWord 4) (inputWord 3) zeros,
      memory 5 (inputWord 2) (outputWord 5)
        (.select 7 (inputWord 3) (inputWord 13)) (laneInputs 8 4)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def divisionOpcodeWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[]
  for signed in [false,true] do
    for bucket in List.finRange 4 do
      result := result.push (← divisionOpcode signed false false (some bucket))
    result := result.push (← divisionOpcode signed true)
  return result ++ #[← divisionOpcode false false true,← divisionSourceFault,← divisionZeroDivisor]

end ZkEvm.Circuit
