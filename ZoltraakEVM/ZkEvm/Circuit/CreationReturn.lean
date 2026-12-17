import ZkEvm.Circuit.CodeLoading
import ZkEvm.Circuit.FrameReturn

/-! Constructor retirement. Kind1 tokens authorize these consumers; CALL's
kind0 protocol stays separate. Code deposit is paid before real runtime-code
loading. Successful installation journals both authenticated account fields. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

def creationReturnWord (first : Nat) : BVExpr 256 := callInputWord first

def creationReturnByte (first offset : Nat) : BVExpr 8 :=
  .extract 0 8 (.shiftRight (creationReturnWord first)
    (.append (.un .not (.extract 0 5 (scalarInput offset))) (.const (0 : BitVec 3)) rfl : BVExpr 8))

/-- The admitted maximum24576 fits15bits; price200·length fits23bits. -/
def creationReturnDeposit (length : BVExpr 15) : BVExpr 32 :=
  let wide : BVExpr 23 := zeroExtend length 8
  zeroExtend (.bin (.bin (.shiftLeft wide (.const (7 : BitVec 8))) .add
    (.shiftLeft wide (.const (6 : BitVec 8)))) .add
    (.shiftLeft wide (.const (3 : BitVec 8)))) 9

def creationReturnSaved (first mark : Nat) : Array (Array PortWord) :=
  #[laneInputs first 4,laneInputs (first+4) 4,
    #[constantWord 0,constantWord 0,inputWord mark,constantWord 1]]

/-- Private50 payload is run,child,startClock,dispatch,parent,code,PC,gas,
height,codeSize,paid,mark. It exposes no parent control before rollback. -/
def creationReturnRollbackPending (gas : PortWord) : Array PortWord :=
  #[constantWord 50,inputWord 0,inputWord 1,inputWord 2,inputWord 15,
    inputWord 8,inputWord 9,inputWord 11,gas,inputWord 13,inputWord 10,
    inputWord 14,inputWord 16]

/-- Failure inputs0–7 halt;8–15 saved110/111;16 mark;17 saved timestamp;
18/19 descriptor/size timestamps;20 current journal head;21–28 old parent
descriptor/size. Rejected status0 appends first RAM word29–32,timestamp33. -/
def creationReturnFailure (rejected : Bool) : Except String NamedCircuit := do
  let clock := scalarInput 2
  let exception : BVExpr 1 := if rejected then .const 1 else .extract 1 1 (scalarInput 3)
  let returned : BVExpr 32 := if rejected then .const 0 else .extract 0 32 (scalarInput 4)
  let gas := rippleAdd (.extract 0 32 (scalarInput 12)) returned
  let dispatchFault : BVExpr 1 := .extract 16 1 (scalarInput 15)
  let length : BVExpr 26 := .extract 0 26 (scalarInput 7)
  let oversized := unsignedLess (.const 24576) length
  let deposit := creationReturnDeposit (.extract 0 15 length)
  let unfunded := unsignedLess (.extract 0 32 (scalarInput 4)) deposit
  let basicFailure := BVExpr.bin oversized .or unfunded
  let prefixActive := BVExpr.bin (.un .not basicFailure) .and (anyBit length)
  let prefixEF := BVExpr.un .not (anyBit (.bin (creationReturnByte 29 6) .xor (.const 0xef)))
  let failed := BVExpr.bin basicFailure .or (.bin prefixActive .and prefixEF)
  let empty := BVExpr.un .not (anyBit length)
  let ordinary := [add64 clock (.const 1),gated (.un .not dispatchFault) (zeroExtend gas.1 32),
    zeroExtend prefixActive 63,.shiftRight (scalarInput 6) (.const (5 : BitVec 8))]
  let previousJournalFrontier : BVExpr 64 := scalarInput (if rejected then 34 else 29)
  let guards := [journalFrontierGuard previousJournalFrontier clock,carry clock,zeroExtend gas.2 63,
    timestampGuard (scalarInput 17) clock,timestampGuard (scalarInput 18) clock,
    timestampGuard (scalarInput 19) clock,borrow (scalarInput 20) (scalarInput 16),
    gated empty (.bin (scalarInput 5) .or (scalarInput 6)),
    gated (.un .not empty) (.bin (scalarInput 5) .xor (scalarInput 1))] ++
    (if rejected then [zeroExtend (.un .not failed) 63,
      gated prefixActive (timestampGuard (scalarInput 33) clock)] else [
      zeroExtend (.un .not (.bin (.extract 0 1 (scalarInput 3)) .xor exception)) 63,
      gated exception (.bin (.bin (scalarInput 4) .or (scalarInput 5)) .or
        (.bin (scalarInput 6) .or (scalarInput 7)))])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zero := Array.replicate 4 (constantWord 0)
  let saved := creationReturnSaved 8 16
  let descriptor := if rejected then zero else
    #[inputWord 5,inputWord 6,inputWord 7,constantWord 0]
  let mut receives := #[
    #[constantWord 16,inputWord 0,inputWord 1,inputWord 2,
      if rejected then constantWord 0 else inputWord 3,inputWord 4,inputWord 5,inputWord 6,inputWord 7],
    #[constantWord 25,inputWord 0,inputWord 1,constantWord 1],
    storageJournalHead (inputWord (if rejected then 34 else 29)) (inputWord 20),
    memory 4 (inputWord 8) (constantWord 0x101) (inputWord 18) (laneInputs 21 4),
    memory 4 (inputWord 8) (constantWord 0x3d) (inputWord 19) (laneInputs 25 4)]
  let mut sends := #[
    memory 4 (inputWord 8) (constantWord 0x101) (inputWord 2) descriptor,
    memory 4 (inputWord 8) (constantWord 0x3d) (inputWord 2)
      #[if rejected then constantWord 0 else inputWord 7,constantWord 0,constantWord 0,constantWord 0],
    #[constantWord 9,inputWord 0,outputWord 0,inputWord 20,inputWord 16,inputWord 1],
    creationReturnRollbackPending (outputWord 1)]
  for cell in [:3] do
    receives := receives.push (memory 4 (inputWord 1) (constantWord (0x110+cell)) (inputWord 17) saved[cell]!)
    sends := sends.push (memory 4 (inputWord 1) (constantWord (0x110+cell)) (inputWord 2) saved[cell]!)
  if rejected then
    let record := fun time => memory 0 (inputWord 1) (outputWord 3) time (laneInputs 29 4)
    receives := receives.push (record (inputWord 33))
    sends := sends.push (record (.select 2 (inputWord 2) (inputWord 33)))
  return {
    name := if rejected then "creation_return_rejected" else "creation_return_failure"
    circuit := ← lower (Array.replicate (if rejected then 35 else 30) 64) expression
    receives
    sends
    zeroInputs := if rejected then #[] else copyScalarBounds 3 2
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def creationReturnAfterRollback : Except String NamedCircuit := do
  return {
    name := "creation_return_after_rollback"
    circuit := ← lower (Array.replicate 13 64) (timestampGuard (scalarInput 2) (scalarInput 12))
    zeroOutputs := Array.range 64
    receives := #[#[constantWord 50] ++ laneInputs 0 12,
      #[constantWord 8,inputWord 0,inputWord 1,inputWord 12,inputWord 11]]
    sends := #[storageJournalHead (inputWord 12) (inputWord 11),
      #[constantWord 2,inputWord 3,inputWord 0,inputWord 12,inputWord 4,inputWord 5,
        inputWord 6,inputWord 7,inputWord 8,inputWord 9,inputWord 10]] }

/-- Successful nonempty start shares halt/saved positions0–17 with failure;
context102 is18–21,its timestamp22,first RAM word23–26,timestamp27. -/
def creationReturnDeployStart : Except String NamedCircuit := do
  let clock := scalarInput 2
  let length : BVExpr 26 := .extract 0 26 (scalarInput 7)
  let deposit := creationReturnDeposit (.extract 0 15 length)
  let gas : BVExpr 32 := rippleSubtract (.extract 0 32 (scalarInput 4)) deposit
  let context := creationReturnWord 18
  let ordinary := [clock,zeroExtend gas 32,
    zeroExtend (.extract 128 32 context) 32,.extract 160 64 context,
    .shiftRight (scalarInput 6) (.const (5 : BitVec 8))]
  let guards := [carry clock,zeroExtend (.un .not (anyBit length)) 63,
    zeroExtend (unsignedLess (.const 24576) length) 63,
    zeroExtend (unsignedLess (.extract 0 32 (scalarInput 4)) deposit) 63,
    zeroExtend (.un .not (anyBit (.bin (creationReturnByte 23 6) .xor (.const 0xef)))) 63,
    .bin (scalarInput 5) .xor (scalarInput 1),timestampGuard (scalarInput 17) clock,
    timestampGuard (scalarInput 22) clock,timestampGuard (scalarInput 27) clock]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let saved := creationReturnSaved 8 16
  let mut receives := #[#[constantWord 16,inputWord 0,inputWord 1,inputWord 2,constantWord 0,
      inputWord 4,inputWord 5,inputWord 6,inputWord 7],
    #[constantWord 25,inputWord 0,inputWord 1,constantWord 1],
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 22) (laneInputs 18 4),
    memory 0 (inputWord 1) (outputWord 4) (inputWord 27) (laneInputs 23 4)]
  let mut sends := #[
    #[constantWord 51,inputWord 0,inputWord 1,inputWord 2,outputWord 0,
      inputWord 8,inputWord 9,inputWord 10,inputWord 11,inputWord 12,inputWord 13,
      inputWord 14,inputWord 15,inputWord 16,inputWord 18,inputWord 19,outputWord 2,
      outputWord 3,outputWord 1,inputWord 7],
    #[constantWord 36,inputWord 0,inputWord 2,outputWord 0,inputWord 7,constantWord 1,
      inputWord 1,inputWord 6],
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 2) (laneInputs 18 4),
    memory 0 (inputWord 1) (outputWord 4) (inputWord 2) (laneInputs 23 4)]
  for cell in [:3] do
    receives := receives.push (memory 4 (inputWord 1) (constantWord (0x110+cell)) (inputWord 17) saved[cell]!)
    sends := sends.push (memory 4 (inputWord 1) (constantWord (0x110+cell)) (inputWord 2) saved[cell]!)
  return {
    name := "creation_return_deploy_start"
    circuit := ← lower (Array.replicate 28 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Finish inputs follow private51 payload0–18;19handle,20–23digest;
24result timestamp;25/26parent returndata timestamps;27parent refund,28its
timestamp;29child refund,30its timestamp;31–38old returndata words.
Install:39head,40–43old hash,44–47old metadata,48/49account timestamps,
50–73two prior undo triples,74/75their timestamps,76loader end clock.
Empty:39saved timestamp,40–43context102,44context timestamp;other unused
positions are pruned. Empty reads halt/cold fields directly, without51. -/
def creationReturnSuccess (install : Bool) : Except String NamedCircuit := do
  let clock := scalarInput (if install then 76 else 3)
  let target : BVExpr 160 := if install then .extract 0 160 (creationReturnWord 13)
    else .extract 0 160 (creationReturnWord 40)
  let generation := scalarInput 16
  let gas := rippleAdd (.extract 0 32 (scalarInput 8)) (.extract 0 32 (scalarInput 17))
  let refund := add64 (scalarInput 27) (scalarInput 29)
  let overflow := BVExpr.bin (.un .not (.bin (.extract 63 1 (scalarInput 27)) .xor
    (.extract 63 1 (scalarInput 29)))) .and
    (.bin (.extract 63 1 refund) .xor (.extract 63 1 (scalarInput 27)))
  let head := scalarInput 39
  let second := add64 head (.const 1)
  let ordinary := [zeroExtend (.extract 128 32 target) 32,add64 clock (.const 1),
    gated (.un .not (.extract 16 1 (scalarInput 11))) (zeroExtend gas.1 32),
    zeroExtend (rippleSubtract (.extract 0 11 (scalarInput 9)) (.const 1)) 53,
    refund,second,add64 second (.const 1)] ++
    wordLimbs (undoHeader target generation 16)
  let previousJournalFrontier : BVExpr 64 := scalarInput 77
  let guards := [carry clock,zeroExtend gas.2 63,zeroExtend overflow 63] ++
    (List.range 3).map (fun index => timestampGuard (scalarInput (24+index)) clock) ++
    [timestampGuard (scalarInput 28) clock,timestampGuard (scalarInput 30) clock] ++
    (if install then [journalFrontierGuard previousJournalFrontier clock,borrow clock (scalarInput 3),borrow head (scalarInput 12),
      carry head,carry second,timestampGuard (scalarInput 48) clock,
      timestampGuard (scalarInput 49) clock,timestampGuard (scalarInput 74) clock,
      timestampGuard (scalarInput 75) clock] else [
      timestampGuard (scalarInput 39) clock,timestampGuard (scalarInput 44) clock])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zero := Array.replicate 4 (constantWord 0)
  let owner := #[inputWord (if install then 13 else 40),inputWord (if install then 14 else 41),outputWord 0]
  let mut receives := #[
    memory 3 (inputWord 4) (outputWord 3) (inputWord 24) zero,
    memory 4 (inputWord 4) (constantWord 0x101) (inputWord 25) (laneInputs 31 4),
    memory 4 (inputWord 4) (constantWord 0x3d) (inputWord 26) (laneInputs 35 4)]
  let mut sends := #[
    memory 3 (inputWord 4) (outputWord 3) (if install then inputWord 76 else inputWord 3)
      (owner ++ #[constantWord 0]),
    memory 4 (inputWord 4) (constantWord 0x101) (if install then inputWord 76 else inputWord 3) zero,
    memory 4 (inputWord 4) (constantWord 0x3d) (if install then inputWord 76 else inputWord 3) zero,
    #[constantWord 2,inputWord 11,inputWord 0,outputWord 1,inputWord 4,inputWord 5,
      inputWord 7,outputWord 2,inputWord 9,inputWord 6,inputWord 10]]
  for child in [true,false] do
    let frame := if child then inputWord 1 else inputWord 4
    let old := if child then inputWord 29 else inputWord 27
    receives := receives.push (memory 4 frame (constantWord 0x103) (inputWord (if child then 30 else 28))
      #[old,constantWord 0,constantWord 0,constantWord 0])
    sends := sends.push (memory 4 frame (constantWord 0x103) (if install then inputWord 76 else inputWord 3)
      #[if child then old else outputWord 4,constantWord 0,constantWord 0,constantWord 0])
  if install then
    receives := receives ++ #[#[constantWord 51] ++ laneInputs 0 19,
      #[constantWord 40,inputWord 0,inputWord 2,inputWord 76,inputWord 19,inputWord 18] ++ laneInputs 20 4,
      storageJournalHead (inputWord 77) (inputWord 39)]
    sends := sends.push (storageJournalHead (outputWord 1) (outputWord 6))
    for entry in [:2] do
      let key := #[constantWord (entry+1),constantWord 0,constantWord 0,constantWord 0]
      let before := laneInputs (40+4*entry) 4
      let after := if entry = 0 then laneInputs 20 4 else
        #[inputWord 44,inputWord 19,inputWord 18,inputWord 47]
      receives := receives.push (kvPort (constantWord 16) owner (inputWord 16) key (inputWord (48+entry)) before)
      sends := sends.push (kvPort (constantWord 16) owner (inputWord 16) key (inputWord 76) after)
      let undo := #[laneOutputs 7 4,key,before]
      for cell in [:3] do
        let index := if entry = 0 then inputWord 39 else outputWord 5
        receives := receives.push (memory (8+cell) (inputWord 0) index (inputWord (74+entry))
          (Array.replicate 4 (constantWord 0)))
        sends := sends.push (memory (8+cell) (inputWord 0) index (inputWord 76) undo[cell]!)
  else
    receives := receives ++ #[
      #[constantWord 16,inputWord 0,inputWord 1,inputWord 3,constantWord 0,inputWord 17,
        constantWord 0,constantWord 0,constantWord 0],
      #[constantWord 25,inputWord 0,inputWord 1,constantWord 1],
      memory 4 (inputWord 1) (constantWord 0x102) (inputWord 44) (laneInputs 40 4)]
    sends := sends.push (memory 4 (inputWord 1) (constantWord 0x102) (inputWord 3) (laneInputs 40 4))
    let saved := creationReturnSaved 4 12
    for cell in [:3] do
      receives := receives.push (memory 4 (inputWord 1) (constantWord (0x110+cell)) (inputWord 39) saved[cell]!)
      sends := sends.push (memory 4 (inputWord 1) (constantWord (0x110+cell)) (inputWord 3) saved[cell]!)
  return {
    name := if install then "creation_return_install" else "creation_return_empty_success"
    circuit := ← lower (Array.replicate (if install then 78 else 45) 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def creationReturnWorkers : Except String (Array NamedCircuit) := do
  return #[← creationReturnFailure false,← creationReturnFailure true,
    ← creationReturnAfterRollback,← creationReturnDeployStart,
    ← creationReturnSuccess false,← creationReturnSuccess true]

end ZkEvm.Circuit
