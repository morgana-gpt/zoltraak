import ZkEvm.Circuit.AccountOpcodes

/-! SELFDESTRUCT transfers balances and marks transaction-created accounts
for final deletion. Nonce, code and storage remain until root commit. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

inductive SelfDestructKind where
  | selfBeneficiary | separateBeneficiary | zeroEmptyTouch | wrapEmptyTouch | pessimistic
  deriving DecidableEq

/-- Variables 8–12 are beneficiary, context, sender balance, recipient
balance and recipient metadata. Variables 13–27 hold five groups of three
reserved journal-value slots (ignored). Scalars 28–49 hold record timestamps, warmth and
lifecycle bits, five journal timestamps, trail head, paid memory and
the rare beneficiary's touched and sticky timestamps and bits. -/
def selfDestructOpcode (kind : SelfDestructKind) : Except String NamedCircuit := do
  let self := kind == .selfBeneficiary
  let zeroTouch := kind == .zeroEmptyTouch
  let wrapTouch := kind == .wrapEmptyTouch
  let rareTouch := zeroTouch || wrapTouch
  let pessimistic := kind == .pessimistic
  let beneficiary : BVExpr 160 := .extract 0 160 (.var 8 : BVExpr 256)
  let context : BVExpr 256 := .var 9
  let sender : BVExpr 160 := .extract 0 160 context
  let generation : BVExpr 64 := .extract 160 64 context
  let static : BVExpr 1 := .extract 224 1 context
  let different := anyBit (.bin beneficiary .xor sender)
  let separate : BVExpr 1 := if pessimistic then different else .const (if self then 0 else 1)
  let senderBalance : BVExpr 256 := .var 10
  let recipientBalance : BVExpr 256 := .var 11
  let metadata : BVExpr 256 := .var 12
  let senderHasBalance := anyBit senderBalance
  let dead := BVExpr.un .not (.bin (anyBit recipientBalance) .or
    (.bin (anyBit (.extract 0 64 metadata)) .or (anyBit (.extract 128 64 metadata))))
  let warm : BVExpr 1 := .extract 0 1 (scalarInput 34)
  let created : BVExpr 1 := if pessimistic then .const 0 else .extract 0 1 (scalarInput 36)
  let destroyed : BVExpr 1 := if pessimistic then .const 0 else .extract 0 1 (scalarInput 38)
  let existed : BVExpr 1 := .extract 192 1 metadata
  let touched : BVExpr 1 := if rareTouch then .extract 0 1 (scalarInput 47) else .const 0
  let stickyActive : BVExpr 1 := if zeroTouch then .un .not
    (anyBit (.bin beneficiary .xor (.const 3))) else .const 0
  let touchCandidate := BVExpr.bin (.bin separate .and (.un .not senderHasBalance)) .and (.bin dead .and existed)
  let recipientSum : BVExpr 256 := .bin recipientBalance .add senderBalance
  let recipientWithoutNonceOrCode := BVExpr.un .not
    (.bin (anyBit (.extract 0 64 metadata)) .or (anyBit (.extract 128 64 metadata)))
  let wrapCandidate := BVExpr.bin (.bin separate .and senderHasBalance) .and
    (.bin existed .and (.bin recipientWithoutNonceOrCode .and (.un .not (anyBit recipientSum))))
  let newAccount := BVExpr.bin (.bin separate .and senderHasBalance) .and dead
  let price := add64 (scalarConstant 5000) (add64
    (scalarChoice warm (scalarConstant 0) (scalarConstant 2600))
    (scalarChoice newAccount (scalarConstant 25000) (scalarConstant 0)))
  let baseFailed := BVExpr.bin (scalarLess remainingGas (scalarConstant 5000)) .or
    (.bin (scalarLess stackHeight (scalarConstant 1)) .or (scalarLess (scalarConstant 1024) stackHeight))
  let contextActive : BVExpr 1 := if pessimistic then .un .not baseFailed else .const 1
  let readActive : BVExpr 1 := if pessimistic then .bin contextActive .and (.un .not static) else .const 1
  let recipientRead := BVExpr.bin (.bin readActive .and separate) .and
    (if pessimistic then senderHasBalance else .const 1)
  let priceFailed := scalarLess remainingGas price
  let performed := BVExpr.bin readActive .and (.un .not priceFailed)
  let coldActive : BVExpr 1 := if pessimistic then .const 0 else .un .not warm
  let senderChange : BVExpr 1 := if pessimistic || zeroTouch then .const 0 else
    .bin senderHasBalance .and (.bin separate .or created)
  let recipientChange : BVExpr 1 := if pessimistic || zeroTouch then .const 0 else .bin separate .and senderHasBalance
  let metadataChange := BVExpr.bin recipientChange .and (.un .not existed)
  let destroyedChange := BVExpr.bin created .and (.un .not destroyed)
  let active := [coldActive,senderChange,recipientChange,
    if rareTouch then .un .not touched else metadataChange,destroyedChange]
  let mut index := scalarInput 44
  let mut indices := []
  for changed in active do
    indices := indices ++ [if pessimistic then .const 0 else index]
    index := add64 index (zeroExtend changed 63)
  let entries := if pessimistic then [] else if self then [0,1,4]
    else if zeroTouch then [0,3,4] else [0,1,2,3,4]
  let headers := entries.flatMap fun entry => wordLimbs (undoHeader
    (if entry == 0 || entry == 2 || entry == 3 then beneficiary else sender)
    generation (if entry == 0 then 14 else if entry == 4 || (rareTouch && entry == 3) then 22 else 16))
  let recipientAfter : BVExpr 256 := if pessimistic || self || zeroTouch then .const 0 else recipientSum
  let ordinary := [add64 (scalarInput 3) (scalarConstant 1),
    scalarSubtract stackHeight (scalarConstant 1),scalarSubtract remainingGas price,
    zeroExtend contextActive 63,zeroExtend readActive 63,zeroExtend recipientRead 63,
    zeroExtend (.extract 128 32 sender) 32,zeroExtend (.extract 128 32 beneficiary) 32,generation,
    (if pessimistic then zeroExtend warm 63 else .const 1),
    (if pessimistic then .const 0 else .const 1),zeroExtend created 63,
    scalarChoice created (scalarConstant 1) (zeroExtend destroyed 63)] ++
    active.map (fun changed => zeroExtend changed 63) ++
    [if pessimistic then .const 0 else index] ++ indices ++ wordLimbs recipientAfter ++ headers
  let previousJournalFrontier : BVExpr 64 := scalarInput 50
  let currentJournalClock : BVExpr 64 := scalarInput 3
  let mut guards := [journalFrontierGuard previousJournalFrontier currentJournalClock,carry (scalarInput 3),
    gated contextActive (timestampGuard (scalarInput 29) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 28) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 30) (scalarInput 3)),
    gated readActive (timestampGuard (scalarInput 33) (scalarInput 3)),
    gated recipientRead (timestampGuard (scalarInput 31) (scalarInput 3)),
    gated recipientRead (timestampGuard (scalarInput 32) (scalarInput 3))]
  if pessimistic then guards := guards ++ [borrow (scalarInput 3) (scalarConstant 1),zeroExtend performed 63]
  else
    guards := guards ++ [zeroExtend baseFailed 63,zeroExtend static 63,zeroExtend priceFailed 63,
      zeroExtend (if self then different else .un .not different) 63,
      timestampGuard (scalarInput 35) (scalarInput 3),
      gated created (timestampGuard (scalarInput 37) (scalarInput 3))]
    if !self && !wrapTouch then
      guards := guards ++ [zeroExtend (if zeroTouch then .un .not touchCandidate else touchCandidate) 63]
    if !self && !zeroTouch then
      guards := guards ++ [zeroExtend (if wrapTouch then .un .not wrapCandidate else wrapCandidate) 63]
    if rareTouch then guards := guards ++ [timestampGuard (scalarInput 46) (scalarInput 3),
      gated stickyActive (timestampGuard (scalarInput 48) (scalarInput 3))]
    for entry in entries do
      let changed := active.getD entry (.const 0)
      guards := guards ++ [gated changed
        (timestampGuard (scalarInput (39 + entry)) (scalarInput 3)),
        gated changed (carry (indices.getD entry (.const 0)))]
  let stickySelector := ordinary.length
  let ordinary := ordinary ++ [zeroExtend stickyActive 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ Array.replicate 20 256 ++ Array.replicate 22 64 ++ #[64]) expression
  let choose := fun selector yes no => PortWord.select selector yes no
  let zeros := Array.replicate 4 (constantWord 0)
  let senderOwner := #[inputWord 12,inputWord 13,outputWord 6]
  let beneficiaryOwner := #[inputWord 8,inputWord 9,outputWord 7]
  let account := fun owner key time value => kvPort (constantWord 16) owner (outputWord 8)
    #[constantWord key,constantWord 0,constantWord 0,constantWord 0] time value
  let warmth := fun time value => kvPort (constantWord 14) beneficiaryOwner (outputWord 8) zeros time value
  let warmBefore := #[inputWord 94,constantWord 0,constantWord 0,constantWord 0]
  let mut receives := #[
    control (constantWord 0xff)
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 105),
    memory 3 (inputWord 1) (outputWord 1) (inputWord 88) (laneInputs 8 4),
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 89) (laneInputs 12 4),
    account senderOwner 0 (inputWord 90) (laneInputs 16 4),warmth (inputWord 93) warmBefore]
  let mut sends := #[
    memory 3 (inputWord 1) (outputWord 1) (choose 4 (inputWord 3) (inputWord 88)) (laneInputs 8 4),
    memory 4 (inputWord 1) (constantWord 0x102) (choose 3 (inputWord 3) (inputWord 89)) (laneInputs 12 4),
    account senderOwner 0 (choose 4 (inputWord 3) (inputWord 90))
      (chooseWords 14 zeros (laneInputs 16 4)),
    warmth (choose 4 (inputWord 3) (inputWord 93)) #[outputWord 9,constantWord 0,constantWord 0,constantWord 0]]
  if !self then
    receives := receives ++ #[account beneficiaryOwner 0 (inputWord 91) (laneInputs 20 4),
      account beneficiaryOwner 2 (inputWord 92) (laneInputs 24 4)]
    sends := sends ++ #[account beneficiaryOwner 0 (choose 5 (inputWord 3) (inputWord 91))
      (chooseWords 15 (laneOutputs 24 4) (laneInputs 20 4)),
      account beneficiaryOwner 2 (choose 5 (inputWord 3) (inputWord 92))
        #[inputWord 24,inputWord 25,inputWord 26,
          if rareTouch then inputWord 27 else choose 16 (constantWord 1) (inputWord 27)]]
  if pessimistic then
    sends := sends.push (control (constantWord 65536) (outputWord 0) (inputWord 4)
      (constantWord 0) (inputWord 6) (inputWord 105))
  else
    let lifecycle := fun key time value => kvPort (constantWord 22) senderOwner (outputWord 8)
      #[constantWord key,constantWord 0,constantWord 0,constantWord 0] time value
    let createdValue := #[inputWord 96,constantWord 0,constantWord 0,constantWord 0]
    let destroyedValue := #[inputWord 98,constantWord 0,constantWord 0,constantWord 0]
    receives := receives ++ #[lifecycle 0 (inputWord 95) createdValue,lifecycle 1 (inputWord 97) destroyedValue,
      accountJournalHead (inputWord 110) (inputWord 104)]
    sends := sends ++ #[lifecycle 0 (inputWord 3) createdValue,
      lifecycle 1 (choose 11 (inputWord 3) (inputWord 97)) #[outputWord 12,constantWord 0,constantWord 0,constantWord 0],
      accountJournalHead (outputWord 0) (outputWord 18),frameHalt (outputWord 0) (constantWord 0) (outputWord 2)]
    if rareTouch then
      let touchPort := fun time value => kvPort (constantWord 22) beneficiaryOwner (outputWord 8)
        #[constantWord 2,constantWord 0,constantWord 0,constantWord 0] time value
      receives := receives.push (touchPort (inputWord 106) #[inputWord 107,constantWord 0,constantWord 0,constantWord 0])
      sends := sends.push (touchPort (inputWord 3) #[constantWord 1,constantWord 0,constantWord 0,constantWord 0])
    if zeroTouch then
      let stickyPort := fun time value => kvPort (constantWord 22) beneficiaryOwner (outputWord 8)
        #[constantWord 3,constantWord 0,constantWord 0,constantWord 0] time value
      receives := receives.push (stickyPort (inputWord 108) #[inputWord 109,constantWord 0,constantWord 0,constantWord 0])
      sends := sends.push (stickyPort (choose stickySelector (inputWord 3) (inputWord 108))
        #[choose stickySelector (constantWord 1) (inputWord 109),constantWord 0,constantWord 0,constantWord 0])
    for (entry, position) in entries.zipIdx do
      let beforeValue := if entry == 0 || entry == 4 || (rareTouch && entry == 3) then zeros else
        laneInputs (if entry == 1 then 16 else if entry == 2 then 20 else 24) 4
      let key := #[constantWord (if entry == 3 then 2 else if entry == 4 then 1 else 0),
        constantWord 0,constantWord 0,constantWord 0]
      let cells := #[laneOutputs (28 + 4 * position) 4,key,beforeValue]
      for cell in [:3] do
        let before := Array.replicate 4 (constantWord 0)
        receives := receives.push (memory (8 + cell) (inputWord 0) (outputWord (19 + entry))
          (inputWord (99 + entry)) before)
        sends := sends.push (memory (8 + cell) (inputWord 0) (outputWord (19 + entry))
          (choose (13 + entry) (inputWord 3) (inputWord (99 + entry)))
          (chooseWords (13 + entry) cells[cell]! before))
  let mut bounds := opcodeScalarBounds ++ copyScalarBounds 105 21 ++ copyScalarBounds 94 1 ++
    ((Array.range 31).map (· + 12 * 64 + 225))
  if !self then bounds := bounds ++ copyScalarBounds 27 1
  if !pessimistic then bounds := bounds ++ copyScalarBounds 96 1 ++ copyScalarBounds 98 1
  if rareTouch then bounds := bounds ++ copyScalarBounds 107 1
  if zeroTouch then bounds := bounds ++ copyScalarBounds 109 1
  return {
    name := opcodeComponentName 0xff (if pessimistic then "pessimistic" else s!"variant_{if self then 1 else if zeroTouch then 3 else if wrapTouch then 4 else 2}")
    circuit
    zeroInputs := bounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def selfDestructWorkers : Except String (Array NamedCircuit) := do
  return #[← selfDestructOpcode .selfBeneficiary,← selfDestructOpcode .separateBeneficiary,
    ← selfDestructOpcode .zeroEmptyTouch,← selfDestructOpcode .wrapEmptyTouch,
    ← selfDestructOpcode .pessimistic]

end ZkEvm.Circuit
