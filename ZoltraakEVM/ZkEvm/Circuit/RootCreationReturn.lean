import ZkEvm.Circuit.CreationReturn
import ZkEvm.Circuit.RootNative

/-! Root constructor completion. Entry supplies92 instead of72. These
consumers authenticate the raw halt and emit result71 directly; no halt is
replayed and no token can authorize an unchecked raw success. Nonempty
runtime code uses the real snapshot/hash loader before journaled install. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

/-- Common physical inputs0…11: run,generation,frame,target3,haltClock,
status,gas,outputOwner,outputOffset,outputSize. Entry owns the canonical
target address and the raw halt producer owns its gas/output geometry. -/
def rootConstructorContext : Array PortWord :=
  #[constantWord 92] ++ laneInputs 0 6

def rootConstructorHalt (status gas owner offset size : PortWord) : Array PortWord :=
  #[constantWord 16,inputWord 0,inputWord 2,inputWord 6,status,gas,owner,offset,size]

def rootConstructorPass (failure : Bool) : Except String NamedCircuit := do
  let status : BVExpr 2 := .extract 0 2 (scalarInput 7)
  let isFailure : BVExpr 1 := .bin (.extract 0 1 status) .xor (.extract 1 1 status)
  let ⟨_,expression⟩ := packWords (if failure then
    [zeroExtend status 62,zeroExtend (.un .not isFailure) 63] else [scalarInput 0])
  let resultStatus := if failure then outputWord 0 else constantWord 0
  let owner := if failure then inputWord 9 else constantWord 0
  let offset := if failure then inputWord 10 else constantWord 0
  let size := if failure then inputWord 11 else constantWord 0
  return {
    name := if failure then "root_creation_failure" else "root_creation_empty_success"
    circuit := ← lower (Array.replicate 12 64) expression
    receives := #[rootConstructorContext,
      rootConstructorHalt resultStatus (inputWord 8) owner offset size]
    sends := #[rootExecutionResult (inputWord 0) (inputWord 2) (inputWord 6)
      resultStatus (inputWord 8) (constantWord 0) owner offset size]
    zeroOutputs := if failure then (Array.range 64).map (· + 64) else #[] }

/-- The raw success adds its first RAM word at12…15 and prior timestamp16.
The caller's output-owner hint9 is unused: a nonempty constructor view belongs
to its actual frame. Rejection gates the byte read off when size/gas already
establish failure; that inactive pair cancels at its real supplied timestamp. -/
def rootConstructorRuntime (reject : Bool) : Except String NamedCircuit := do
  let clock := scalarInput 6
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 8)
  let length : BVExpr 26 := .extract 0 26 (scalarInput 11)
  let offset : BVExpr 26 := .extract 0 26 (scalarInput 10)
  let oversized := unsignedLess (.const 24576) length
  let deposit := creationReturnDeposit (.extract 0 15 length)
  let unfunded := unsignedLess gas deposit
  let basicFailure := BVExpr.bin oversized .or unfunded
  let nonempty := anyBit length
  let prefixActive := if reject then
    BVExpr.bin (.un .not basicFailure) .and nonempty else .const 1
  let forbiddenPrefix := BVExpr.un .not
    (anyBit (.bin (creationReturnByte 12 10) .xor (.const 0xef)))
  let failed := BVExpr.bin basicFailure .or (.bin prefixActive .and forbiddenPrefix)
  let gasAfter : BVExpr 32 := rippleSubtract gas deposit
  let ordinary := [zeroExtend gas 32,zeroExtend length 38,zeroExtend offset 38,
    zeroExtend (.extract 5 21 offset) 43,zeroExtend gasAfter 32,
    zeroExtend prefixActive 63] ++ (if reject then [add64 clock (.const 1)] else [])
  let guards := if reject then
    [carry clock,zeroExtend (.un .not failed) 63,
      gated prefixActive (timestampGuard (scalarInput 16) clock)]
    else [zeroExtend (.un .not nonempty) 63,zeroExtend oversized 63,
      zeroExtend unfunded 63,zeroExtend forbiddenPrefix 63,
      timestampGuard (scalarInput 16) clock]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let source := fun stamp => memory 0 (inputWord 2) (outputWord 3) stamp (laneInputs 12 4)
  let mut sends := #[source (.select 5 (inputWord 6) (inputWord 16))]
  if reject then
    sends := sends.push (rootExecutionResult (inputWord 0) (inputWord 2) (outputWord 6)
      (constantWord 2) (constantWord 0) (constantWord 0) (constantWord 0)
      (constantWord 0) (constantWord 0))
  else
    sends := sends ++ #[#[constantWord 93] ++ laneInputs 0 6 ++
      #[inputWord 6,outputWord 4,inputWord 2,outputWord 2,outputWord 1],
      #[constantWord 36,inputWord 0,inputWord 6,inputWord 6,outputWord 1,
        constantWord 1,inputWord 2,outputWord 2]]
  return {
    name := if reject then "root_creation_rejected" else "root_creation_load_runtime"
    circuit := ← lower (Array.replicate 17 64) expression
    receives := #[rootConstructorContext,rootConstructorHalt (constantWord 0)
      (outputWord 0) (inputWord 2) (outputWord 2) (outputWord 1),source (inputWord 16)]
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs0…10 are private93: run,generation,frame,target3,halt-clock
ticket,postdeposit gas,outputOwner,offset,size.11 loader clock;12 handle;
13…16 new digest;17…20 old digest;21…24 old metadata;25/26 account stamps;
27 journal top;28…39/40…51 reserved undo-value triples (ignored);52/53 coupled undo stamps. -/
def rootConstructorInstall : Except String NamedCircuit := do
  let clock := scalarInput 11
  let head := scalarInput 27
  let second := add64 head (.const 1)
  let target : BVExpr 160 := .extract 0 160 (creationReturnWord 3)
  let ordinary := [add64 clock (.const 1),second,add64 second (.const 1)] ++
    wordLimbs (undoHeader target (scalarInput 1) 16)
  let previousJournalFrontier : BVExpr 64 := scalarInput 54
  let guards := [journalFrontierGuard previousJournalFrontier clock,carry clock,carry head,carry second,
    timestampGuard (scalarInput 6) clock,
    timestampGuard (scalarInput 25) clock,timestampGuard (scalarInput 26) clock,
    timestampGuard (scalarInput 52) clock,timestampGuard (scalarInput 53) clock]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let owner := laneInputs 3 3
  let mut receives := #[#[constantWord 93] ++ laneInputs 0 11,
    #[constantWord 40,inputWord 0,inputWord 6,inputWord 11,inputWord 12,inputWord 10] ++
      laneInputs 13 4,storageJournalHead (inputWord 54) (inputWord 27)]
  let mut sends := #[storageJournalHead (outputWord 0) (outputWord 2),
    rootExecutionResult (inputWord 0) (inputWord 2) (outputWord 0) (constantWord 0)
      (inputWord 7) (constantWord 0) (inputWord 8) (inputWord 9) (inputWord 10)]
  for entry in [:2] do
    let key := #[constantWord (entry+1),constantWord 0,constantWord 0,constantWord 0]
    let before := laneInputs (17+4*entry) 4
    let after := if entry = 0 then laneInputs 13 4 else
      #[inputWord 21,inputWord 12,inputWord 10,inputWord 24]
    receives := receives.push (kvPort (constantWord 16) owner (inputWord 1)
      key (inputWord (25+entry)) before)
    sends := sends.push (kvPort (constantWord 16) owner (inputWord 1) key (inputWord 11) after)
    let undo := #[laneOutputs 3 4,key,before]
    for cell in [:3] do
      let index := if entry = 0 then inputWord 27 else outputWord 1
      receives := receives.push (memory (8+cell) (inputWord 0) index (inputWord (52+entry))
        (Array.replicate 4 (constantWord 0)))
      sends := sends.push (memory (8+cell) (inputWord 0) index (inputWord 11) undo[cell]!)
  return {
    name := "root_creation_install"
    circuit := ← lower (Array.replicate 55 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootCreationReturnWorkers : Except String (Array NamedCircuit) := do
  return #[← rootConstructorPass true,← rootConstructorPass false,
    ← rootConstructorRuntime true,← rootConstructorRuntime false,← rootConstructorInstall]

end ZkEvm.Circuit
