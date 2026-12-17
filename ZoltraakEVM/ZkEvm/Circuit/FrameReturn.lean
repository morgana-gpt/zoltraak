import ZkEvm.Circuit.FrameExit
import ZkEvm.Circuit.StorageJournal

/-! Shared CALL-family return consumers. Entry supplies three saved parent
cells and one suspended-child token. Return updates the parent, then waits
for rollback and the shared copy engine before exposing parent hot control. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

/-- The continuation fields already bound by a terminal record and the
saved parent context. The copy ticket is the return-start clock. -/
structure ParentResumption where
  run : PortWord
  childFrame : PortWord
  copyTicket : PortWord
  dispatch : PortWord
  parentFrame : PortWord
  codeOwner : PortWord
  programCounter : PortWord
  gas : PortWord
  stackHeight : PortWord
  codeSize : PortWord
  paidMemoryWords : PortWord
  returnOwner : PortWord
  returnOffset : PortWord
  copySize : PortWord
  outputOffset : PortWord

def ParentResumption.copyCursor (parent : ParentResumption) (clock : PortWord) : Array PortWord :=
  #[constantWord 17,parent.run,parent.copyTicket,clock,constantWord 0,
    parent.returnOwner,parent.returnOffset,parent.parentFrame,parent.outputOffset,
    parent.copySize,parent.copySize,constantWord 0]

def ParentResumption.copyContinuation (parent : ParentResumption) : Array PortWord :=
  #[constantWord 7,parent.run,parent.copyTicket,parent.dispatch,parent.parentFrame,
    parent.codeOwner,parent.programCounter,parent.gas,parent.stackHeight,
    parent.codeSize,parent.paidMemoryWords]

/-- Flag 26 retains the complete continuation during journal rollback.
The saved mark is bound again by the flag-8 completion record. -/
def ParentResumption.rollbackPending (parent : ParentResumption) (mark : PortWord) : Array PortWord :=
  #[constantWord 26,parent.run,parent.childFrame,parent.copyTicket,parent.dispatch,
    parent.parentFrame,parent.codeOwner,parent.programCounter,parent.gas,
    parent.stackHeight,parent.codeSize,parent.paidMemoryWords,parent.returnOwner,
    parent.returnOffset,parent.copySize,parent.outputOffset,mark]

/-- Forty physical input words. Scalars0–7 are the halt record;
8–18 the saved parent fields (the reserved fourth limb of0x112 is literal0);
19–22 prior timestamps for result/descriptor/size/coupled saved context;
23–26 child/parent refunds and their timestamps;27 journal top;
28–39 the three previous256-bit parent metadata words. -/
def frameReturnStart (success : Bool) : Except String NamedCircuit := do
  let clock := scalarInput 2
  let previousJournalFrontier : BVExpr 64 := scalarInput 31
  let parentHeight : BVExpr 11 := .extract 0 11 (scalarInput 13)
  let gasSum := rippleAdd (.extract 0 32 (scalarInput 12)) (.extract 0 32 (scalarInput 4))
  let dispatchFault : BVExpr 1 := .extract 16 1 (scalarInput 15)
  let childRefund := scalarInput 23
  let parentRefund := scalarInput 24
  let refundSum := add64 childRefund parentRefund
  let childSign : BVExpr 1 := .extract 63 1 childRefund
  let parentSign : BVExpr 1 := .extract 63 1 parentRefund
  let refundSign : BVExpr 1 := .extract 63 1 refundSum
  let refundOverflow := BVExpr.bin (.un .not (.bin childSign .xor parentSign)) .and
    (.bin refundSign .xor childSign)
  let empty := BVExpr.un .not (anyBit (.extract 0 26 (scalarInput 7)))
  let status : BVExpr 2 := .extract 0 2 (scalarInput 3)
  let exception : BVExpr 1 := .extract 1 1 status
  let copied := copyMinimum (.extract 0 26 (scalarInput 7)) (.extract 0 26 (scalarInput 17))
  let ordinary := [add64 clock (scalarConstant 1),
    gated (.un .not dispatchFault) (zeroExtend gasSum.1 32),
    zeroExtend (rippleSubtract parentHeight (.const 1)) 53,
    zeroExtend copied 38,if success then refundSum else .const 0]
  let mut guards := [carry clock,
    zeroExtend (.un .not (anyBit (.bin (scalarInput 1) .xor (scalarInput 8)))) 63,
    zeroExtend (.un .not (anyBit parentHeight)) 63,
    zeroExtend (unsignedLess (.const 1024) parentHeight) 63,
    zeroExtend gasSum.2 63,
    zeroExtend (.bin dispatchFault .and (anyBit (.extract 0 16 (scalarInput 15)))) 63,
    gated empty (.bin (scalarInput 5) .or (scalarInput 6)),
    gated (.un .not empty) (.bin (scalarInput 5) .xor (scalarInput 1))] ++
    (List.range 4).map (fun index => timestampGuard (scalarInput (19 + index)) clock)
  if success then guards := guards ++ [zeroExtend refundOverflow 63,
    timestampGuard (scalarInput 25) clock,timestampGuard (scalarInput 26) clock]
  else guards := guards ++ [
    zeroExtend (.un .not (.bin (.extract 0 1 status) .xor exception)) 63,
    gated exception (.bin (.bin (scalarInput 4) .or (scalarInput 5)) .or
      (.bin (scalarInput 6) .or (scalarInput 7))),
    borrow (scalarInput 27) (scalarInput 18),
    journalFrontierGuard previousJournalFrontier clock]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 28 64 ++ Array.replicate 3 256 ++
    (if success then #[] else #[64])) expression
  let parent : ParentResumption := {
    run := inputWord 0,childFrame := inputWord 1,copyTicket := inputWord 2,
    dispatch := inputWord 15,parentFrame := inputWord 8,codeOwner := inputWord 9,
    programCounter := inputWord 11,gas := outputWord 1,stackHeight := inputWord 13,
    codeSize := inputWord 10,paidMemoryWords := inputWord 14,returnOwner := inputWord 5,
    returnOffset := inputWord 6,copySize := outputWord 3,outputOffset := inputWord 16 }
  let saved := #[laneInputs 8 4,laneInputs 12 4,
    #[inputWord 16,inputWord 17,inputWord 18,constantWord 0]]
  let mut receives := #[
    #[constantWord 16,inputWord 0,inputWord 1,inputWord 2,
      if success then constantWord 0 else inputWord 3,
      inputWord 4,inputWord 5,inputWord 6,inputWord 7],
    #[constantWord 25,inputWord 0,inputWord 1],
    memory 3 (inputWord 8) (outputWord 2) (inputWord 19) (laneInputs 28 4),
    memory 4 (inputWord 8) (constantWord 0x101) (inputWord 20) (laneInputs 32 4),
    memory 4 (inputWord 8) (constantWord 0x3d) (inputWord 21) (laneInputs 36 4)]
  let mut sends := #[
    memory 3 (inputWord 8) (outputWord 2) (inputWord 2)
      #[constantWord (if success then 1 else 0),constantWord 0,constantWord 0,constantWord 0],
    memory 4 (inputWord 8) (constantWord 0x101) (inputWord 2)
      #[inputWord 5,inputWord 6,inputWord 7,constantWord 0],
    memory 4 (inputWord 8) (constantWord 0x3d) (inputWord 2)
      #[inputWord 7,constantWord 0,constantWord 0,constantWord 0]]
  for cell in [:3] do
    receives := receives.push (memory 4 (inputWord 1) (constantWord (0x110 + cell))
      (inputWord 22) saved[cell]!)
    sends := sends.push (memory 4 (inputWord 1) (constantWord (0x110 + cell))
      (inputWord 2) saved[cell]!)
  if success then
    for child in [true,false] do
      let owner := if child then inputWord 1 else inputWord 8
      let value := if child then inputWord 23 else inputWord 24
      receives := receives.push (memory 4 owner (constantWord 0x103)
        (inputWord (if child then 25 else 26))
        #[value,constantWord 0,constantWord 0,constantWord 0])
      sends := sends.push (memory 4 owner (constantWord 0x103) (inputWord 2)
        #[if child then value else outputWord 4,constantWord 0,constantWord 0,constantWord 0])
    sends := sends ++ #[parent.copyCursor (outputWord 0),parent.copyContinuation]
  else
    receives := receives.push (storageJournalHead (inputWord 40) (inputWord 27))
    sends := sends ++ #[
      #[constantWord 9,inputWord 0,outputWord 0,inputWord 27,inputWord 18,inputWord 1],
      parent.rollbackPending (inputWord 18)]
  return {
    name := if success then "frame_call_return_success" else "frame_call_return_failure"
    circuit
    receives
    sends
    zeroInputs := copyScalarBounds 4 32 ++ copyScalarBounds 6 26 ++ copyScalarBounds 7 26 ++
      copyScalarBounds 12 32 ++ copyScalarBounds 13 11 ++ copyScalarBounds 14 21 ++
      copyScalarBounds 15 17 ++ copyScalarBounds 16 26 ++ copyScalarBounds 17 26 ++
      (if success then #[] else copyScalarBounds 3 2)
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- Join rollback completion to its unique suspended continuation. The
clock returned by rollback, not the earlier halt clock, starts copying. -/
def frameReturnAfterRollback : Except String NamedCircuit := do
  let parent : ParentResumption := {
    run := inputWord 0,childFrame := inputWord 1,copyTicket := inputWord 2,
    dispatch := inputWord 3,parentFrame := inputWord 4,codeOwner := inputWord 5,
    programCounter := inputWord 6,gas := inputWord 7,stackHeight := inputWord 8,
    codeSize := inputWord 9,paidMemoryWords := inputWord 10,returnOwner := inputWord 11,
    returnOffset := inputWord 12,copySize := inputWord 13,outputOffset := inputWord 14 }
  return {
    name := "frame_call_return_after_rollback"
    circuit := ← lower (Array.replicate 17 64)
      (timestampGuard (scalarInput 2) (scalarInput 16))
    zeroOutputs := Array.range 64
    receives := #[parent.rollbackPending (inputWord 15),
      #[constantWord 8,inputWord 0,inputWord 1,inputWord 16,inputWord 15]]
    sends := #[storageJournalHead (inputWord 16) (inputWord 15),
      parent.copyCursor (inputWord 16),parent.copyContinuation] }

/-- Three added protocol workers; copy/rollback helpers are shared. -/
def frameReturnWorkers : Except String (Array NamedCircuit) := do
  return #[← frameReturnStart true,← frameReturnStart false,← frameReturnAfterRollback]

end ZkEvm.Circuit
