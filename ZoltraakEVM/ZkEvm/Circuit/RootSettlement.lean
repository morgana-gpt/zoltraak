import ZkEvm.Circuit.RootNative
import ZkEvm.Circuit.FrameReturn

/-! Retire one admitted message's journal after its root result. Root
admission starts the journal at zero. Failure runs the existing owned undo
loop to zero before exposing settlement; account cleanup uses its actual
postrollback endpoints, including the nonjournaled sticky-touch bit. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

/-- The eleven-word settlement result preserves the output view and gas,
and adds the raw signed refund-counter bits. Fees/refund caps, output-byte
binding and state-root authentication remain the enclosing boundary's work. -/
def rootSettledResult (run frame clock status gas space owner offset size refund : PortWord) :
    Array PortWord :=
  #[constantWord 88,run,frame,clock,status,gas,space,owner,offset,size,refund]

/-- Inputs0…8 retain result71's fields; input3 is unused because status0
is literal. Inputs9/10 are refund bits/prior timestamp;11 final journal top.
The consumed journal head is retired, not reset or exposed for more writes. -/
def rootSettleSuccess : Except String NamedCircuit := do
  let ordinary := [add64 (scalarInput 2) (.const 1)]
  let previousJournalFrontier : BVExpr 64 := scalarInput 12
  let currentClock := scalarInput 2
  let guards := [journalFrontierGuard previousJournalFrontier currentClock,
    carry currentClock,timestampGuard (scalarInput 10) currentClock]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let refund := fun stamp => memory 4 (inputWord 1) (constantWord 0x103) stamp
    #[inputWord 9,constantWord 0,constantWord 0,constantWord 0]
  return {
    name := "root_settle_success"
    circuit := ← lower (Array.replicate 13 64) expression
    receives := #[rootExecutionResult (inputWord 0) (inputWord 1) (inputWord 2)
      (constantWord 0) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 7) (inputWord 8),
      storageJournalHead (inputWord 12) (inputWord 11),refund (inputWord 10)]
    sends := #[refund (inputWord 2),rootSettledResult (inputWord 0) (inputWord 1)
      (outputWord 0) (constantWord 0) (inputWord 4) (inputWord 5) (inputWord 6)
      (inputWord 7) (inputWord 8) (inputWord 9)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Inputs0…8 are result71's fields;9 is the actual journal head.
Status1/2 is canonical at the receive port. No timed resource is accessed,
so rollback can start at the already-fresh root-result clock. -/
def rootSettleFailure : Except String NamedCircuit := do
  let status : BVExpr 2 := .extract 0 2 (scalarInput 3)
  let isFailure : BVExpr 1 := .bin (.extract 0 1 status) .xor (.extract 1 1 status)
  let previousJournalFrontier : BVExpr 64 := scalarInput 10
  let currentClock := scalarInput 2
  let ⟨_,expression⟩ := packWords [zeroExtend status 62,zeroExtend (.un .not isFailure) 63,
    journalFrontierGuard previousJournalFrontier currentClock]
  return {
    name := "root_settle_failure"
    circuit := ← lower (Array.replicate 11 64) expression
    receives := #[rootExecutionResult (inputWord 0) (inputWord 1) (inputWord 2)
      (outputWord 0) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 7) (inputWord 8),
      storageJournalHead (inputWord 10) (inputWord 9)]
    sends := #[#[constantWord 9,inputWord 0,inputWord 2,inputWord 9,constantWord 0,inputWord 1],
      #[constantWord 87,inputWord 0,inputWord 1,outputWord 0] ++ laneInputs 4 5]
    zeroOutputs := Array.range 128 |>.map (· + 64) }

/-- Inputs0…7 are saved run/frame/status/gas/output fields;8 is the
actual completed rollback clock. Completion8 has the same run/frame and
literal mark0. Unique root ownership binds it to the single failure start. -/
def rootSettleAfterRollback : Except String NamedCircuit := do
  return {
    name := "root_settle_after_rollback"
    circuit := ← lower (Array.replicate 9 64) (scalarInput 0)
    receives := #[#[constantWord 87] ++ laneInputs 0 8,
      #[constantWord 8,inputWord 0,inputWord 1,inputWord 8,constantWord 0]]
    sends := #[rootSettledResult (inputWord 0) (inputWord 1) (inputWord 8)
      (inputWord 2) (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6)
      (inputWord 7) (constantWord 0)] }

def rootSettlementWorkers : Except String (Array NamedCircuit) := do
  return #[← rootSettleSuccess,← rootSettleFailure,← rootSettleAfterRollback]

end ZkEvm.Circuit
