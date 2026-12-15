import ZkEvm.Circuit.StorageJournal

/-! Transient storage and warm/cold persistent loads. Every access is
an inline memory or KV history pair. A cold persistent load appends an
undo entry for its slot-warmth bit, so call rollback restores warmth. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive StorageReadKind where
  | transientLoad | transientStore | persistentWarm | persistentCold | persistentPessimistic
  deriving DecidableEq

/-- Variable 11 is the authenticated cold-frame field at key 0x102:
owner[0..159], transaction generation[160..223], static bit[224]. -/
def storageContextOwner : BVExpr 160 := .extract 0 160 (.var 11 : BVExpr 256)
def storageContextGeneration : BVExpr 64 := .extract 160 64 (.var 11 : BVExpr 256)
def storageContextStatic : BVExpr 1 := .extract 224 1 (.var 11 : BVExpr 256)

/-- Inputs 0–7 are execution control. Variables 8–15 are code, key,
new value, storage context, previous KV value, and the three prior undo
cells. Variables 16–21 are key/value/context/KV/journal/code timestamps;
22 next dispatch, 23 paid memory, 24 trail top, 25 warm timestamp, 26 warm bit.
The journal timestamp is common to all three cells at one trail index. -/
def storageReadOpcode (kind : StorageReadKind) (pessimistic : Bool := false) :
    Except String NamedCircuit := do
  let store := kind == .transientStore
  let persistent := kind == .persistentWarm || kind == .persistentCold ||
    kind == .persistentPessimistic
  let dynamicWarm := kind == .persistentPessimistic
  let exceptional := pessimistic || dynamicWarm
  let journals := store || kind == .persistentCold || dynamicWarm
  let opcode := if persistent then 0x54 else if store then 0x5d else 0x5c
  let variant := if kind == .persistentCold then 2 else 1
  let warm : BVExpr 1 := if dynamicWarm then .extract 0 1 (scalarInput 26)
    else .const (if kind == .persistentWarm then 1 else 0)
  let price := if persistent then scalarChoice warm (scalarConstant 100) (scalarConstant 2100)
    else scalarConstant 100
  let baseFailed : BVExpr 1 := .extract 0 1 <|
    .bin (borrow remainingGas (scalarConstant 100)) .or
      (.bin (borrow stackHeight (scalarConstant (if store then 2 else 1))) .or
        (borrow (scalarConstant 1024) stackHeight))
  let baseActive : BVExpr 1 := if exceptional then .un .not baseFailed else .const 1
  let priceFailed := scalarLess remainingGas price
  let allowed : BVExpr 1 := if store then .un .not storageContextStatic else .const 1
  let performed : BVExpr 1 := if exceptional then
    .bin (.bin baseActive .and allowed) .and (.un .not priceFailed) else .const 1
  let accessActive := if persistent then baseActive else performed
  let journalActive := if store then performed else if journals then
    BVExpr.bin performed .and (.un .not warm) else .const 0
  let codeIsActive := BVExpr.bin performed .and (codeActive (scalarInput 4) (scalarInput 7))
  let fetched := gated codeIsActive (instructionByte (.var 8) (scalarInput 4))
  let undo := undoHeader storageContextOwner storageContextGeneration (if store then 12 else 13)
  let warmAfter := scalarChoice performed (scalarConstant 1) (zeroExtend warm 63)
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract remainingGas price,
    (if store then scalarSubtract stackHeight (scalarConstant 2) else stackHeight),
    scalarSubtract stackHeight (scalarConstant 1),scalarSubtract stackHeight (scalarConstant 2),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend baseActive 63,zeroExtend accessActive 63,zeroExtend performed 63,
    zeroExtend codeIsActive 63,zeroExtend journalActive 63,
    zeroExtend (.extract 128 32 storageContextOwner) 32,storageContextGeneration,
    add64 (scalarInput 24) (scalarConstant 1),warmAfter] ++ wordLimbs undo
  let mut guards := [carry (scalarInput 3),
    (if exceptional then borrow (scalarInput 3) (scalarConstant 1) else .const 0),
    gated performed (carry (scalarInput 4)),
    gated baseActive (timestampGuard (scalarInput 18) (scalarInput 3)),
    gated accessActive (timestampGuard (scalarInput 16) (scalarInput 3)),
    gated performed (timestampGuard (scalarInput 19) (scalarInput 3)),
    gated codeIsActive (timestampGuard (scalarInput 21) (scalarInput 3))]
  if store then guards := guards ++ [gated performed
    (timestampGuard (scalarInput 17) (scalarInput 3))]
  if persistent then guards := guards ++ [gated accessActive
    (timestampGuard (scalarInput 25) (scalarInput 3))]
  if journals then guards := guards ++ [gated journalActive (carry (scalarInput 24)),
    gated journalActive (timestampGuard (scalarInput 20) (scalarInput 3))]
  if exceptional then guards := guards ++ [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
  else guards := guards ++ [zeroExtend baseFailed 63,zeroExtend priceFailed 63,
    zeroExtend (.un .not allowed) 63,
    .bin fetched .xor (.bin (scalarInput 22) .and (scalarConstant 255)),
    .shiftRight (scalarInput 22) (.const (16 : BitVec 8))]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ Array.replicate 8 256 ++ Array.replicate 11 64) expr
  let key := laneInputs 12 4
  let newValue := laneInputs 16 4
  let context := laneInputs 20 4
  let oldValue := laneInputs 24 4
  let code := laneInputs 8 4
  let owner := #[inputWord 20,inputWord 21,outputWord 13]
  let record := fun time value => kvPort (constantWord (if persistent then 11 else 12))
    owner (outputWord 14) key time value
  let choose := fun selector yes no => PortWord.select selector yes no
  let mut receives := #[
    control (constantWord ((if exceptional then 0 else 256 * variant) + opcode))
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 47),
    memory 3 (inputWord 1) (outputWord 4) (inputWord 40) key,
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 42) context,
    record (inputWord 43) oldValue,
    memory 5 (inputWord 2) (outputWord 6) (inputWord 45) code]
  let mut sends := #[
    control (if exceptional then constantWord 65536 else inputWord 46)
      (outputWord 0) (choose 10 (outputWord 1) (inputWord 4))
      (if exceptional then constantWord 0 else outputWord 2)
      (choose 10 (outputWord 3) (inputWord 6)) (inputWord 47),
    memory 3 (inputWord 1) (outputWord 4) (choose 9 (inputWord 3) (inputWord 40))
      (if store then key else chooseWords 10 oldValue key),
    memory 4 (inputWord 1) (constantWord 0x102) (choose 8 (inputWord 3) (inputWord 42)) context,
    record (choose 10 (inputWord 3) (inputWord 43))
      (if store then chooseWords 10 newValue oldValue else oldValue),
    memory 5 (inputWord 2) (outputWord 6) (choose 11 (inputWord 3) (inputWord 45)) code]
  if store then
    receives := receives.push (memory 3 (inputWord 1) (outputWord 5) (inputWord 41) newValue)
    sends := sends.push (memory 3 (inputWord 1) (outputWord 5)
      (choose 10 (inputWord 3) (inputWord 41)) newValue)
  if persistent then
    let oldWarm := #[if dynamicWarm then inputWord 50 else constantWord (if kind == .persistentWarm then 1 else 0),
      constantWord 0,constantWord 0,constantWord 0]
    receives := receives.push (kvPort (constantWord 13) owner (outputWord 14) key (inputWord 49) oldWarm)
    sends := sends.push (kvPort (constantWord 13) owner (outputWord 14) key
      (choose 9 (inputWord 3) (inputWord 49))
      #[outputWord 16,constantWord 0,constantWord 0,constantWord 0])
  if journals then
    receives := receives.push (storageJournalHead (inputWord 48))
    sends := sends.push (storageJournalHead (choose 12 (outputWord 15) (inputWord 48)))
    let newCells := #[laneOutputs 17 4,key,
      if store then oldValue else #[constantWord 0,constantWord 0,constantWord 0,constantWord 0]]
    for cell in [:3] do
      let before := laneInputs (28 + 4 * cell) 4
      receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 48) (inputWord 44) before)
      sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 48)
        (choose 12 (inputWord 3) (inputWord 44)) (chooseWords 12 newCells[cell]! before))
  return {
    name := s!"opcode_{opcode}_{if exceptional then "pessimistic" else s!"variant_{variant}"}"
    circuit
    zeroInputs := opcodeScalarBounds ++ (Array.range 31).map (· + 20 * 64 + 225) ++
      (if dynamicWarm then (Array.range 63).map (· + 50 * 64 + 1) else #[])
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def storageOpcodeWorkers : Except String (Array NamedCircuit) := do
  let mut result ← storageJournalWorkers
  for kind in [StorageReadKind.transientLoad, .transientStore] do
    for pessimistic in [false,true] do result := result.push (← storageReadOpcode kind pessimistic)
  for kind in [StorageReadKind.persistentWarm, .persistentCold, .persistentPessimistic] do
    result := result.push (← storageReadOpcode kind)
  return result

end ZkEvm.Circuit
