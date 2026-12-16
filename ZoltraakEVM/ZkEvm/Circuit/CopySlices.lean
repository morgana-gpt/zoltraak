import ZkEvm.Circuit.Copy

/-! Shared partial-word copies on the memory-history bus. Separate
physical cases coalesce an aliased target with either source read.
All active records in one visit use the same timestamp. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def copyInputValue (first : Nat) : Array PortWord :=
  (Array.range 4).map fun limb => inputWord (first + limb)

def copyOutputValue (first : Nat) : Array PortWord :=
  (Array.range 4).map fun limb => outputWord (first + limb)

def copyScalarBounds (word width : Nat) : Array Nat :=
  (Array.range (64 - width)).map (· + 64 * word + width)

inductive CopyFragmentKind where
  | zero | separate | first | second
  deriving DecidableEq

/-- Request flag 19: run, ticket, clock, source namespace/owner/index,
source byte offset, target owner/index/byte offset, count, valid count. -/
def copyFragmentRequest : Array PortWord :=
  #[constantWord 19] ++ (Array.range 12).map inputWord

/-- Variables 0–11 are the request. Variables 12–14 are first source,
second source and old target words; 15–17 are their old timestamps.
The four kinds partition zero padding and the three alias cases. -/
def copyFragment (kind : CopyFragmentKind) : Except String NamedCircuit := do
  let isZero := kind == .zero
  let separate := kind == .separate
  let firstAlias := kind == .first
  let secondAlias := kind == .second
  let space : BVExpr 3 := .extract 0 3 (scalarInput 3)
  let sourceOffset : BVExpr 5 := .extract 0 5 (scalarInput 6)
  let targetIndex : BVExpr 64 := zeroExtend (.extract 0 21 (scalarInput 8)) 43
  let targetOffset : BVExpr 5 := .extract 0 5 (scalarInput 9)
  let count : BVExpr 6 := .extract 0 6 (scalarInput 10)
  let valid : BVExpr 6 := .extract 0 6 (scalarInput 11)
  let sourceEnd : BVExpr 7 := .bin (zeroExtend sourceOffset 2) .add (zeroExtend valid 1)
  let targetEnd : BVExpr 7 := .bin (zeroExtend targetOffset 2) .add (zeroExtend count 1)
  let crosses := unsignedLess (.const 32) sourceEnd
  let secondActive : BVExpr 1 := if secondAlias then .const 1 else crosses
  let nextSource := add64 (scalarInput 5) (scalarConstant 1)
  let same := fun index : BVExpr 64 => BVExpr.un .not (anyBit
    (.bin (zeroExtend space 61) .or (.bin (.bin (scalarInput 4) .xor (scalarInput 7))
      .or (.bin index .xor targetIndex))))
  let allowed := BVExpr.bin (.bin (.un .not (anyBit space)) .or
    (.un .not (anyBit (.bin space .xor (.const 2))))) .or
      (.un .not (anyBit (.bin space .xor (.const 5))))
  let first : BVExpr 256 := .var 12
  let second : BVExpr 256 := .var 13
  let old : BVExpr 256 := if firstAlias then first else if secondAlias then second else .var 14
  let updated := copyFragmentValue old
    (if isZero then .const 0 else first) (if isZero then .const 0 else second)
    sourceOffset targetOffset count (if isZero then .const 0 else valid)
  let ordinary := wordLimbs updated ++ [add64 (scalarInput 2) (scalarConstant 1),
    nextSource,zeroExtend secondActive 63]
  let mut guards := [carry (scalarInput 2),
    zeroExtend (.un .not (anyBit count)) 63,
    zeroExtend (unsignedLess (.const 32) targetEnd) 63,
    zeroExtend (unsignedLess count valid) 63,
    zeroExtend (.un .not allowed) 63]
  if isZero then guards := guards ++ [zeroExtend (anyBit valid) 63]
  else
    guards := guards ++ [zeroExtend (.un .not (anyBit valid)) 63,
      timestampGuard (scalarInput 15) (scalarInput 2),
      gated secondActive (carry (scalarInput 5)),
      gated secondActive (timestampGuard (scalarInput 16) (scalarInput 2))]
  if separate then guards := guards ++ [zeroExtend (same (scalarInput 5)) 63,
    zeroExtend (.bin secondActive .and (same nextSource)) 63]
  if firstAlias || secondAlias then guards := guards ++ [zeroExtend space 61,
    .bin (scalarInput 4) .xor (scalarInput 7),
    .bin (if firstAlias then scalarInput 5 else nextSource) .xor targetIndex]
  if secondAlias then guards := guards ++ [zeroExtend (.un .not crosses) 63]
  if isZero || separate then
    guards := guards ++ [timestampGuard (scalarInput 17) (scalarInput 2)]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 12 64 ++ #[256,256,256,64,64,64]) expr
  let source1 := copyInputValue 12
  let source2 := copyInputValue 16
  let target := copyInputValue 20
  let sourceRecord := fun index time value =>
    copyMemory (inputWord 3) (inputWord 4) index time value
  let targetRecord := fun time value =>
    memory 0 (inputWord 7) (inputWord 8) time value
  let mut receives := #[copyFragmentRequest]
  let mut sends := #[#[constantWord 6,inputWord 0,inputWord 1,outputWord 4]]
  if !isZero then
    receives := receives ++ #[sourceRecord (inputWord 5) (inputWord 24) source1,
      sourceRecord (outputWord 5) (inputWord 25) source2]
    sends := sends ++ #[
      sourceRecord (inputWord 5) (inputWord 2) (if firstAlias then copyOutputValue 0 else source1),
      sourceRecord (outputWord 5) (.select 6 (inputWord 2) (inputWord 25))
        (if secondAlias then copyOutputValue 0 else source2)]
  if isZero || separate then
    receives := receives.push (targetRecord (inputWord 26) target)
    sends := sends.push (targetRecord (inputWord 2) (copyOutputValue 0))
  return {
    name := s!"copy_fragment_{if isZero then "zero" else if separate then "separate" else if firstAlias then "first" else "second"}"
    circuit
    zeroInputs := copyScalarBounds 3 3 ++ copyScalarBounds 6 5 ++ copyScalarBounds 8 21 ++
      copyScalarBounds 9 5 ++ copyScalarBounds 10 6 ++ copyScalarBounds 11 6
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

/-- Choose the smaller checked unsigned value. -/
def copyMinimum {width : Nat} (left right : BVExpr width) : BVExpr width :=
  .bin right .xor (.bin (.bin left .xor right) .and
    (.replicate width (unsignedLess left right) (by omega)))

/-- Flag 17 carries a byte-range cursor. The source address advances
only by valid bytes, so padding never wraps a source address. -/
def copySliceCursor (clock source target remaining valid direction : PortWord) : Array PortWord :=
  #[constantWord 17,inputWord 0,inputWord 1,clock,inputWord 3,inputWord 4,source,
    inputWord 6,target,remaining,valid,direction]

/-- A subjob ticket equals its starting clock. The whole-copy ticket
is carried separately, preventing an intermediate completion from
resuming the opcode. Flag 18 omits the clock that the job will supply. -/
def copyPending (source target remaining valid direction : PortWord) : Array PortWord :=
  #[constantWord 18,inputWord 0,inputWord 2,inputWord 1,inputWord 3,inputWord 4,source,
    inputWord 6,target,remaining,valid,direction]

inductive CopyDispatchKind where
  | bulkForward | bulkBackward | fragmentForward | fragmentBackward | zeroBulk
  deriving DecidableEq

/-- Variables 0–10 are run, whole-copy ticket, clock, source namespace,
source owner/address, target owner/address, remaining bytes, valid
source bytes and direction. Forward jobs use a maximal full-word batch
or one boundary fragment. Backward jobs require every byte valid. -/
def copySliceDispatch (kind : CopyDispatchKind) : Except String NamedCircuit := do
  let backward := kind == .bulkBackward || kind == .fragmentBackward
  let fragment := kind == .fragmentForward || kind == .fragmentBackward
  let zero := kind == .zeroBulk
  let space : BVExpr 3 := .extract 0 3 (scalarInput 3)
  let target : BVExpr 26 := .extract 0 26 (scalarInput 7)
  let remaining : BVExpr 26 := .extract 0 26 (scalarInput 8)
  let valid : BVExpr 26 := .extract 0 26 (scalarInput 9)
  let targetEnd : BVExpr 27 := .bin (zeroExtend target 1) .add (zeroExtend remaining 1)
  let sourceEnd : BVExpr 65 := .bin (zeroExtend (scalarInput 5) 1) .add (zeroExtend valid 39)
  let boundary : BVExpr 5 := if backward then .extract 0 5 targetEnd else .extract 0 5 target
  let boundaryNonzero := anyBit boundary
  let backwardRoom : BVExpr 6 := .bin (.const 32) .xor
    (.bin (.bin (.const 32) .xor (zeroExtend boundary 1)) .and
      (.replicate 6 boundaryNonzero rfl))
  let room : BVExpr 6 := if backward then backwardRoom else
    rippleSubtract (.const 32) (zeroExtend boundary 1)
  let available := if backward || zero then remaining else copyMinimum remaining valid
  let words : BVExpr 21 := .extract 5 21 available
  let amount : BVExpr 26 := if fragment then copyMinimum remaining (zeroExtend room 20)
    else .append words (.const (0 : BitVec 5)) rfl
  let validAmount : BVExpr 26 := if zero then .const 0 else
    if backward || !fragment then amount else copyMinimum valid amount
  let remainingAfter := rippleSubtract remaining amount
  let validAfter := if backward then remainingAfter else rippleSubtract valid validAmount
  let nextSource := if backward || zero then scalarInput 5 else
    add64 (scalarInput 5) (zeroExtend validAmount 38)
  let nextTarget := if backward then zeroExtend target 38 else
    zeroExtend ((rippleAdd target amount).1) 38
  let jobOffset := if fragment then zeroExtend amount 38 else scalarConstant 32
  let sourceStart := if backward then scalarSubtract (.extract 0 64 sourceEnd) jobOffset
    else scalarInput 5
  let targetStart : BVExpr 64 := if backward then
    scalarSubtract (zeroExtend (.extract 0 26 targetEnd) 38) jobOffset else zeroExtend target 38
  let packedFullWordCursorFields := copyPackedFields space (.extract 0 5 sourceStart)
    (.extract 5 21 targetStart) words (.const (if backward then 1 else 0))
  let ordinary := [
    .shiftRight sourceStart (.const (5 : BitVec 8)),zeroExtend (.extract 0 5 sourceStart) 59,
    .shiftRight targetStart (.const (5 : BitVec 8)),zeroExtend (.extract 0 5 targetStart) 59,
    zeroExtend amount 38,zeroExtend validAmount 38,zeroExtend words 43,
    nextSource,nextTarget,zeroExtend remainingAfter 38,zeroExtend validAfter 38,packedFullWordCursorFields]
  let allowed := BVExpr.bin (.bin (.un .not (anyBit space)) .or
    (.un .not (anyBit (.bin space .xor (.const 2))))) .or
      (.un .not (anyBit (.bin space .xor (.const 5))))
  let mut guards := [zeroExtend (.un .not allowed) 63,
    zeroExtend (unsignedLess remaining valid) 63,
    zeroExtend (.extract 26 1 targetEnd) 63,
    zeroExtend (.extract 64 1 sourceEnd) 63]
  if backward then guards := guards ++ [zeroExtend (.bin valid .xor remaining) 38]
  if zero then guards := guards ++ [zeroExtend valid 38]
  if fragment then
    let short := unsignedLess remaining (.const 32)
    let permitted := if backward then BVExpr.bin boundaryNonzero .or short else
      .bin (.bin boundaryNonzero .or short) .or
        (.bin (anyBit valid) .and (unsignedLess valid (.const 32)))
    guards := guards ++ [zeroExtend (.un .not (anyBit remaining)) 63,
      zeroExtend (.un .not permitted) 63]
  else guards := guards ++ [zeroExtend boundary 59,zeroExtend (.un .not (anyBit words)) 63]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 11 64) expr
  let direction := constantWord (if backward then 1 else 0)
  let job := if zero then
      #[constantWord 20,inputWord 0,inputWord 2,inputWord 2,inputWord 6,outputWord 2,outputWord 6]
    else if fragment then
      #[constantWord 19,inputWord 0,inputWord 2,inputWord 2,inputWord 3,inputWord 4,
        outputWord 0,outputWord 1,inputWord 6,outputWord 2,outputWord 3,outputWord 4,outputWord 5]
    else
      #[constantWord 3,inputWord 0,inputWord 2,inputWord 4,outputWord 0,inputWord 6,
        outputWord 11,inputWord 2]
  return {
    name := s!"copy_slice_{if zero then "zero_bulk" else if fragment then "fragment" else "bulk"}_{if backward then "backward" else "forward"}"
    circuit
    zeroInputs := copyScalarBounds 3 3 ++ copyScalarBounds 7 26 ++
      copyScalarBounds 8 26 ++ copyScalarBounds 9 26
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[copySliceCursor (inputWord 2) (inputWord 5) (inputWord 7)
      (inputWord 8) (inputWord 9) direction]
    sends := #[job,copyPending (outputWord 7) (outputWord 8) (outputWord 9) (outputWord 10) direction] }

/-- Join one completed subjob to its saved cursor, requiring its clock
to advance beyond the subjob ticket. -/
def copySliceNext : Except String NamedCircuit := do
  let guard := timestampGuard (scalarInput 1) (scalarInput 11)
  return {
    name := "copy_slice_next"
    circuit := ← lower (Array.replicate 12 64) guard
    zeroOutputs := Array.range 64
    receives := #[#[constantWord 18] ++ (Array.range 11).map inputWord,
      #[constantWord 6,inputWord 0,inputWord 1,inputWord 11]]
    sends := #[#[constantWord 17,inputWord 0,inputWord 2,inputWord 11,inputWord 3,inputWord 4,
      inputWord 5,inputWord 6,inputWord 7,inputWord 8,inputWord 9,inputWord 10]] }

def copySliceDone : Except String NamedCircuit := do
  return {
    name := "copy_slice_done"
    circuit := ← lower (Array.replicate 11 64) (scalarInput 0)
    zeroInputs := (Array.range 128).map (· + 8 * 64)
    receives := #[#[constantWord 17] ++ (Array.range 11).map inputWord]
    sends := #[#[constantWord 6,inputWord 0,inputWord 1,inputWord 2]] }

/-- A zero-fill batch visits one complete target word per step. -/
def copyZeroFull : Except String NamedCircuit := do
  let index := zeroExtend (.extract 0 21 (scalarInput 4)) 43
  let remaining : BVExpr 21 := .extract 0 21 (scalarInput 5)
  let after := rippleSubtract remaining (.const 1)
  let next := add64 index (scalarConstant 1)
  let ordinary := [add64 (scalarInput 2) (scalarConstant 1),next,zeroExtend after 43]
  let guards := [carry (scalarInput 2),
    zeroExtend (.un .not (anyBit remaining)) 63,
    timestampGuard (scalarInput 7) (scalarInput 2),
    gated (anyBit after) (zeroExtend (.extract 21 1 next) 63)]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  return {
    name := "copy_zero_full"
    circuit := ← lower #[64,64,64,64,64,64,256,64] expr
    zeroInputs := copyScalarBounds 4 21 ++ copyScalarBounds 5 21
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[#[constantWord 20] ++ (Array.range 6).map inputWord,
      memory 0 (inputWord 3) (inputWord 4) (inputWord 10) (copyInputValue 6)]
    sends := #[#[constantWord 20,inputWord 0,inputWord 1,outputWord 0,inputWord 3,outputWord 1,outputWord 2],
      memory 0 (inputWord 3) (inputWord 4) (inputWord 2)
        #[constantWord 0,constantWord 0,constantWord 0,constantWord 0]] }

def copyZeroDone : Except String NamedCircuit := do
  return {
    name := "copy_zero_done"
    circuit := ← lower (Array.replicate 6 64) (scalarInput 0)
    zeroInputs := (Array.range 64).map (· + 5 * 64)
    receives := #[#[constantWord 20] ++ (Array.range 6).map inputWord]
    sends := #[#[constantWord 6,inputWord 0,inputWord 1,inputWord 2]] }

/-- Flag 7 saves execution control without a clock. Only completion of
the whole-copy ticket resumes it; internal batch tickets are different. -/
def copyResume : Except String NamedCircuit := do
  return {
    name := "copy_resume"
    circuit := ← lower (Array.replicate 11 64) (scalarInput 0)
    receives := #[#[constantWord 7] ++ (Array.range 10).map inputWord,
      #[constantWord 6,inputWord 0,inputWord 1,inputWord 10]]
    sends := #[#[constantWord 2,inputWord 2,inputWord 0,inputWord 10,inputWord 3,inputWord 4,
      inputWord 5,inputWord 6,inputWord 7,inputWord 8,inputWord 9]] }

def copySliceWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[]
  for kind in [CopyFragmentKind.zero, .separate, .first, .second] do
    result := result.push (← copyFragment kind)
  for kind in [CopyDispatchKind.bulkForward, .bulkBackward, .fragmentForward, .fragmentBackward, .zeroBulk] do
    result := result.push (← copySliceDispatch kind)
  result := result.push (← copySliceNext)
  result := result.push (← copySliceDone)
  result := result.push (← copyZeroFull)
  result := result.push (← copyZeroDone)
  result := result.push (← copyResume)
  return result

def copySliceComponents : Except String (Array NamedCircuit) := do
  return (← copyComponents) ++ (← copySliceWorkers)

end ZkEvm.Circuit
