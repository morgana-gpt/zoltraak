import ZkEvm.Circuit.StoragePricing

/-! SSTORE binds original/current/new words, slot warmth and a signed
frame refund counter. Both possible undo entries are inlined into the
opcode worker; no storage or journal service component is used. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

/-- Mode0 is the single pessimistic component; modes1/2 are warm/cold.
Variables0–7 are control;8–13 code/key/new/context/current/original;
14–19 reserved slots for two old undo triples (ignored);20–27 key/new/context/
current/original/warm/undo-warm/undo-store timestamps;28 refund64;
29 refund timestamp;30 code timestamp;31 reserved legacy next dispatch;32 paid memory;
33 trail top;34 the pessimistic warmth bit. -/
def persistentStoreOpcode (mode : Fin 3) : Except String NamedCircuit := do
  let previousJournalFrontier : BVExpr 64 := scalarInput 35
  let currentJournalClock : BVExpr 64 := scalarInput 3
  let pessimistic := mode.val == 0
  let warm : BVExpr 1 := if pessimistic then .extract 0 1 (scalarInput 34)
    else .const (if mode.val = 1 then 1 else 0)
  let next : BVExpr 256 := .var 10
  let current : BVExpr 256 := .var 12
  let original : BVExpr 256 := .var 13
  let quote := storagePricing original current next warm
  let baseFailed : BVExpr 1 := .bin (scalarLess remainingGas (scalarConstant 2301)) .or
    (.bin (.extract 0 1 (borrow stackHeight (scalarConstant 2))) .or
      (.extract 0 1 (borrow (scalarConstant 1024) stackHeight)))
  let contextActive : BVExpr 1 := if pessimistic then .un .not baseFailed else .const 1
  let readActive : BVExpr 1 := if pessimistic then
    .bin contextActive .and (.un .not storageContextStatic) else .const 1
  let priceFailed := scalarLess remainingGas quote.1
  let performed : BVExpr 1 := if pessimistic then
    .bin readActive .and (.un .not priceFailed) else .const 1
  let coldActive := BVExpr.bin performed .and (.un .not warm)
  let storeActive := BVExpr.bin performed .and (.un .not (storageEqual current next))
  let codeIsActive := performed
  let fetched := gated codeIsActive (instructionByte (.var 8) (scalarInput 4))
  let storeIndex := add64 (scalarInput 33) (zeroExtend coldActive 63)
  let headAfter := add64 storeIndex (zeroExtend storeActive 63)
  let refundAfter := add64 (scalarInput 28) quote.2
  let oldSign : BVExpr 1 := .extract 63 1 (scalarInput 28)
  let deltaSign : BVExpr 1 := .extract 63 1 quote.2
  let newSign : BVExpr 1 := .extract 63 1 refundAfter
  let refundOverflow := BVExpr.bin (.un .not (.bin oldSign .xor deltaSign)) .and
    (.bin newSign .xor oldSign)
  let warmAfter := scalarChoice performed (scalarConstant 1) (zeroExtend warm 63)
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract remainingGas quote.1,scalarSubtract stackHeight (scalarConstant 2),
    scalarSubtract stackHeight (scalarConstant 1),scalarSubtract stackHeight (scalarConstant 2),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend contextActive 63,zeroExtend readActive 63,zeroExtend performed 63,
    zeroExtend codeIsActive 63,zeroExtend coldActive 63,zeroExtend storeActive 63,
    zeroExtend (.extract 128 32 storageContextOwner) 32,storageContextGeneration,
    storeIndex,headAfter,warmAfter,refundAfter,quote.1] ++
    wordLimbs (undoHeader storageContextOwner storageContextGeneration 13) ++
    wordLimbs (undoHeader storageContextOwner storageContextGeneration 11)
  let guards := [journalFrontierGuard previousJournalFrontier currentJournalClock,carry (scalarInput 3),
    (if pessimistic then borrow (scalarInput 3) (scalarConstant 1) else .const 0),
    gated performed (carry (scalarInput 4)),
    gated contextActive (timestampGuard (scalarInput 22) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 20) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 21) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 23) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 24) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 25) (scalarInput 3)),
    gated performed (timestampGuard (scalarInput 29) (scalarInput 3)),
    gated coldActive (timestampGuard (scalarInput 26) (scalarInput 3)),
    gated storeActive (timestampGuard (scalarInput 27) (scalarInput 3)),
    gated codeIsActive (timestampGuard (scalarInput 30) (scalarInput 3)),
    gated coldActive (carry (scalarInput 33)),gated storeActive (carry storeIndex),
    zeroExtend (.bin performed .and refundOverflow) 63] ++
    (if pessimistic then [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
      else [zeroExtend baseFailed 63,zeroExtend priceFailed 63,zeroExtend storageContextStatic 63])
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ Array.replicate 12 256 ++ Array.replicate 15 64 ++ #[64]) expr
  let key := laneInputs 12 4
  let newValue := laneInputs 16 4
  let context := laneInputs 20 4
  let currentValue := laneInputs 24 4
  let originalValue := laneInputs 28 4
  let code := laneInputs 8 4
  let owner := #[inputWord 20,inputWord 21,outputWord 14]
  let record := fun kind time value => kvPort (constantWord kind) owner (outputWord 15) key time value
  let choose := fun selector yes no => PortWord.select selector yes no
  let warmBefore := #[if pessimistic then inputWord 70 else constantWord (if mode.val = 1 then 1 else 0),
    constantWord 0,constantWord 0,constantWord 0]
  let mut receives := #[
    control (constantWord 0x55) (inputWord 3) (inputWord 4)
      (inputWord 5) (inputWord 6) (inputWord 68),
    memory 3 (inputWord 1) (outputWord 4) (inputWord 56) key,
    memory 3 (inputWord 1) (outputWord 5) (inputWord 57) newValue,
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 58) context,
    record 11 (inputWord 59) currentValue,record 15 (inputWord 60) originalValue,
    record 13 (inputWord 61) warmBefore,
    memory 4 (inputWord 1) (constantWord 0x103) (inputWord 65)
      #[inputWord 64,constantWord 0,constantWord 0,constantWord 0],
    memory 5 (inputWord 2) (outputWord 6) (inputWord 66) code,
    storageJournalHead (inputWord 71) (inputWord 69)]
  let mut sends := #[
    control (if pessimistic then constantWord 65536 else outputWord 7)
      (outputWord 0) (choose 10 (outputWord 1) (inputWord 4))
      (if pessimistic then constantWord 0 else outputWord 2)
      (choose 10 (outputWord 3) (inputWord 6)) (inputWord 68),
    memory 3 (inputWord 1) (outputWord 4) (choose 9 (inputWord 3) (inputWord 56)) key,
    memory 3 (inputWord 1) (outputWord 5) (choose 9 (inputWord 3) (inputWord 57)) newValue,
    memory 4 (inputWord 1) (constantWord 0x102) (choose 8 (inputWord 3) (inputWord 58)) context,
    record 11 (choose 9 (inputWord 3) (inputWord 59)) (chooseWords 13 newValue currentValue),
    record 15 (choose 9 (inputWord 3) (inputWord 60)) originalValue,
    record 13 (choose 9 (inputWord 3) (inputWord 61))
      #[outputWord 18,constantWord 0,constantWord 0,constantWord 0],
    memory 4 (inputWord 1) (constantWord 0x103) (choose 10 (inputWord 3) (inputWord 65))
      #[choose 10 (outputWord 19) (inputWord 64),constantWord 0,constantWord 0,constantWord 0],
    memory 5 (inputWord 2) (outputWord 6) (choose 11 (inputWord 3) (inputWord 66)) code,
    storageJournalHead (outputWord 0) (outputWord 17)]
  let zero := #[constantWord 0,constantWord 0,constantWord 0,constantWord 0]
  for entry in (if mode.val = 1 then [1] else [0,1]) do
    let active := if entry = 0 then 12 else 13
    let index := if entry = 0 then inputWord 69 else outputWord 16
    let stamp := inputWord (62 + entry)
    let newCells := #[laneOutputs (if entry = 0 then 21 else 25) 4,key,
      if entry = 0 then zero else currentValue]
    for cell in [:3] do
      let previous := Array.replicate 4 (constantWord 0)
      receives := receives.push (memory (8 + cell) (inputWord 0) index stamp previous)
      sends := sends.push (memory (8 + cell) (inputWord 0) index
        (choose active (inputWord 3) stamp) (chooseWords active newCells[cell]! previous))
  return {
    name := opcodeComponentName 0x55 (if pessimistic then "pessimistic" else s!"variant_{mode.val}")
    circuit
    zeroInputs := opcodeScalarBounds ++ (Array.range 31).map (· + 20 * 64 + 225) ++
      (if pessimistic then (Array.range 63).map (· + 70 * 64 + 1) else #[])
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def persistentStoreWorkers : Except String (Array NamedCircuit) := do
  return #[← storagePricingCircuit,← persistentStoreOpcode 1,
    ← persistentStoreOpcode 2,← persistentStoreOpcode 0]

end ZkEvm.Circuit
