import ZkEvm.Circuit.CreationOpcodes
import ZkEvm.Circuit.StorageJournal

/-! Creator admission precedes address resolution and the future child mark.
One nonce undo survives a child failure and remains reversible by an ancestor.
Soft failure clears parent returndata and resumes the already-reserved zero. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

def creationEntryWord (firstScalar : Nat) : BVExpr 256 :=
  .append (scalarInput (firstScalar + 3)) (.append (scalarInput (firstScalar + 2))
    (.append (scalarInput (firstScalar + 1)) (scalarInput firstScalar) rfl) rfl) rfl

/-- The owned prepared packet has27 payload words. Its source-failure field
is a literal; no other component may forge this continuation family. -/
def creationPreparedRecord (sourceFailed : Bool) : Array PortWord :=
  #[constantWord 43] ++ laneInputs 0 26 ++ #[constantWord (if sourceFailed then 1 else 0)]

/-- Preparation failure needs no new resource visit. The fault dispatcher
receives the original PC, height and memory extent at the prepared clock. -/
def creationSourceAbort : Except String NamedCircuit := do
  return {
    name := "creation_source_abort"
    circuit := ← lower (Array.replicate 27 64) (scalarInput 0)
    receives := #[creationPreparedRecord true]
    sends := #[#[constantWord 2,constantWord 65536,inputWord 0,inputWord 2,
      inputWord 4,inputWord 5,inputWord 6,constantWord 0,inputWord 8,inputWord 9,inputWord 10]] }

/-- Inputs0–26 are the prepared payload;27 depth;28 depth timestamp;
29–32 creator balance;33 balance timestamp;34–37 creator metadata;
38 metadata timestamp. Admission adds39 trail head,40–51 three reserved undo-value slots (ignored)
and52 their common timestamp. Soft failure instead adds39–42 prior
returndata descriptor,43 its timestamp,44–47 prior size and48 its timestamp. -/
def creationCreatorPrecheck (admit : Bool) : Except String NamedCircuit := do
  let stageClock := scalarInput 2
  let context := creationEntryWord 12
  let creator : BVExpr 160 := .extract 0 160 context
  let generation : BVExpr 64 := .extract 160 64 context
  let value := creationEntryWord 16
  let creatorBalance := creationEntryWord 29
  let creatorNonce := scalarInput 34
  let parentDepth : BVExpr 11 := .extract 0 11 (scalarInput 27)
  let depthFailure := BVExpr.un .not (unsignedLess parentDepth (.const 1024))
  let balanceFailure := unsignedLess creatorBalance value
  let nonceFailure := BVExpr.un .not (anyBit (.bin creatorNonce .xor (.const (2^64-1))))
  let failed := BVExpr.bin depthFailure .or (.bin balanceFailure .or nonceFailure)
  let faultContinuation : BVExpr 1 := .extract 16 1 (scalarInput 11)
  let undo := undoHeader creator generation 16
  let ordinary := [add64 stageClock (.const 1),
    (if admit then add64 creatorNonce (.const 1)
      else gated (.un .not faultContinuation) (scalarInput 7)),
    zeroExtend (.extract 128 32 creator) 32,generation] ++
    (if admit then add64 (scalarInput 39) (.const 1) :: wordLimbs undo else [])
  let previousJournalFrontier : BVExpr 64 := scalarInput 53
  let guards := [carry stageClock,zeroExtend (unsignedLess (.const 1024) parentDepth) 63,
    zeroExtend (if admit then failed else .un .not failed) 63,
    timestampGuard (scalarInput 28) stageClock,
    timestampGuard (scalarInput 33) stageClock,
    timestampGuard (scalarInput 38) stageClock] ++
    (if admit then [journalFrontierGuard previousJournalFrontier stageClock,carry (scalarInput 39),timestampGuard (scalarInput 52) stageClock]
     else [timestampGuard (scalarInput 43) stageClock,timestampGuard (scalarInput 48) stageClock])
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let creatorOwner := #[inputWord 12,inputWord 13,outputWord 2]
  let zeros := Array.replicate 4 (constantWord 0)
  let account := fun key time value => kvPort (constantWord 16) creatorOwner (outputWord 3)
    #[constantWord key,constantWord 0,constantWord 0,constantWord 0] time value
  let depth := fun time => memory 4 (inputWord 4) (constantWord 0x104) time
    #[inputWord 27,constantWord 0,constantWord 0,constantWord 0]
  let mut receives := #[creationPreparedRecord false,depth (inputWord 28),
    account 0 (inputWord 33) (laneInputs 29 4),account 2 (inputWord 38) (laneInputs 34 4)]
  let mut sends := #[depth (inputWord 2),account 0 (inputWord 2) (laneInputs 29 4),
    account 2 (inputWord 2) (if admit then #[outputWord 1,inputWord 35,inputWord 36,inputWord 37]
      else laneInputs 34 4)]
  if admit then
    receives := receives.push (storageJournalHead (inputWord 53) (inputWord 39))
    sends := sends ++ #[storageJournalHead (outputWord 0) (outputWord 4),
      ((#[constantWord 45] ++ laneInputs 0 26).set! 3 (outputWord 0)) ++ #[inputWord 34,inputWord 27]]
    let after := #[laneOutputs 5 4,
      #[constantWord 2,constantWord 0,constantWord 0,constantWord 0],laneInputs 34 4]
    for cell in [:3] do
      receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 39)
        (inputWord 52) (Array.replicate 4 (constantWord 0)))
      sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 39) (inputWord 2) after[cell]!)
  else
    receives := receives ++ #[memory 4 (inputWord 4) (constantWord 0x101)
      (inputWord 43) (laneInputs 39 4),memory 4 (inputWord 4) (constantWord 0x3d)
      (inputWord 48) (laneInputs 44 4)]
    sends := sends ++ #[memory 4 (inputWord 4) (constantWord 0x101) (inputWord 2) zeros,
      memory 4 (inputWord 4) (constantWord 0x3d) (inputWord 2) zeros,
      #[constantWord 2,inputWord 11,inputWord 0,outputWord 0,inputWord 4,inputWord 5,
        inputWord 6,outputWord 1,inputWord 8,inputWord 9,inputWord 10]]
  return {
    name := if admit then "creation_creator_admit" else "creation_creator_soft_failure"
    circuit := ← lower (Array.replicate (if admit then 54 else 49) 64) expression
    receives
    sends
    zeroInputs := copyScalarBounds 27 11 ++ copyScalarBounds 37 1
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def creationPrecheckWorkers : Except String (Array NamedCircuit) := do
  return #[← creationSourceAbort,← creationCreatorPrecheck false,← creationCreatorPrecheck true]

end ZkEvm.Circuit
