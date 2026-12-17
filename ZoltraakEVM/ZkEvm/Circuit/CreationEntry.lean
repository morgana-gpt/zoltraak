import ZkEvm.Circuit.CreationPrecheck

/-! Target warmth precedes the constructor mark. Initialization and value
transfer follow it. Empty initcode completes inline; nonempty initcode gets
a fresh frame distinct from its permanent code/snapshot resource owner. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

def creationEmptyCodeHash : Nat :=
  0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470

def creationTargetPacket : Array PortWord := #[constantWord 49] ++ laneInputs 0 32

/-- Payload0–31 is the resolved flag49 record. Extras32–39 target metadata
and raw hash;40 warmth;41–43 their timestamps;44 trail head;45–116 six reserved
undo-value triples (ignored);117–122 coupled timestamps;123 created bit;124 its timestamp;
125–128 creator balance;129 its timestamp;130–133 target balance;134 its
timestamp;135–138 parent return descriptor;139 its timestamp;140–143 prior
return size;144 its timestamp;145 fresh child;146–148 RAM/stack/final bounds;
149–152 first initcode word;153 its timestamp;154 reserved legacy child dispatch. -/
def creationTargetEntry (collision transfer emptyInit : Bool) : Except String NamedCircuit := do
  let entered := !collision && !emptyInit
  let stageClock := scalarInput 2
  let context := creationEntryWord 12
  let creator : BVExpr 160 := .extract 0 160 context
  let generation : BVExpr 64 := .extract 160 64 context
  let target : BVExpr 160 := .extract 0 160 (creationEntryWord 29)
  let sameTarget := BVExpr.un .not (anyBit (.bin target .xor creator))
  let value := creationEntryWord 16
  let existed : BVExpr 1 := .extract 0 1 (scalarInput 35)
  let rawHash := creationEntryWord 36
  let hashEmpty := BVExpr.un .not (anyBit (.bin rawHash .xor (.const (.ofNat 256 creationEmptyCodeHash))))
  let collides := BVExpr.bin (anyBit (scalarInput 32)) .or
    (.bin (anyBit rawHash) .and (.un .not hashEmpty))
  let warmActive := BVExpr.un .not (.extract 0 1 (scalarInput 40))
  let hashActive := BVExpr.bin (.un .not existed) .and (.un .not hashEmpty)
  let createdActive := BVExpr.un .not (.extract 0 1 (scalarInput 123))
  let childMark := add64 (scalarInput 44) (zeroExtend warmActive 63)
  let hashIndex := add64 childMark (.const 1)
  let createdIndex := add64 hashIndex (zeroExtend hashActive 63)
  let senderIndex := add64 createdIndex (zeroExtend createdActive 63)
  let recipientIndex := add64 senderIndex (.const 1)
  let finalHead := if collision then childMark else
    if transfer then add64 recipientIndex (.const 1) else senderIndex
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 7)
  let retained : BVExpr 32 := .shiftRight gas (.const (6 : BitVec 8))
  let forwarded := rippleSubtract gas retained
  let faultParent : BVExpr 1 := .extract 16 1 (scalarInput 11)
  let firstByte : BVExpr 64 := if entered then
    zeroExtend (.extract 248 8 (creationEntryWord 149)) 56 else .const 0
  let firstDefined := opcodeDefined firstByte
  let childContext : BVExpr 256 := .append (.const (0 : BitVec 32))
    (.append generation target rfl) rfl
  let senderAfter := if transfer then rippleSubtract (creationEntryWord 125) value else .const 0
  let recipientAfter := if transfer then (rippleAdd (creationEntryWord 130) value).1 else .const 0
  let ordinary := [add64 stageClock (.const 1),generation,
    zeroExtend (.extract 128 32 creator) 32,zeroExtend warmActive 63,
    zeroExtend hashActive 63,zeroExtend createdActive 63,childMark,finalHead,childMark,
    hashIndex,createdIndex,senderIndex,recipientIndex,zeroExtend retained 32,
    zeroExtend forwarded 32,gated (.un .not faultParent) (if collision then zeroExtend retained 32 else scalarInput 7),
    firstByte,scalarConstant (if entered then 1 else 0),zeroExtend firstDefined 63,
    scalarChoice firstDefined firstByte (.const 65536),gated firstDefined (zeroExtend forwarded 32),
    add64 (scalarInput 145) (.const 1),add64 (scalarInput 27) (.const 1),
    scalarSubtract (scalarInput 8) (.const 1)] ++
    wordLimbs (undoHeader target generation 14) ++
    wordLimbs (undoHeader target generation 16) ++
    wordLimbs (undoHeader target generation 22) ++
    wordLimbs (undoHeader creator generation 16) ++
    wordLimbs senderAfter ++ wordLimbs recipientAfter ++ wordLimbs childContext ++
    wordLimbs (zeroExtend creator 96) ++ wordLimbs (zeroExtend target 96) ++
    [gated existed (scalarInput 33),gated existed (scalarInput 34),zeroExtend existed 63]
  let active := #[warmActive,(if collision then .const 0 else .const 1),
    (if collision then .const 0 else hashActive),(if collision then .const 0 else createdActive),
    (if transfer then .const 1 else .const 0),(if transfer then .const 1 else .const 0)]
  let indices := #[scalarInput 44,childMark,hashIndex,createdIndex,senderIndex,recipientIndex]
  let previousJournalFrontier : BVExpr 64 := scalarInput 155
  let mut guards := [journalFrontierGuard previousJournalFrontier stageClock,carry stageClock,
    timestampGuard (scalarInput 41) stageClock,timestampGuard (scalarInput 42) stageClock,
    timestampGuard (scalarInput 43) stageClock,
    zeroExtend (if collision then .un .not collides else collides) 63]
  for entry in [:6] do
    if entry = 0 || (!collision && (entry < 4 || transfer)) then
      guards := guards ++ [gated (active.getD entry (.const 0)) (carry (indices.getD entry (.const 0))),
        gated (active.getD entry (.const 0)) (timestampGuard (scalarInput (117 + entry)) stageClock)]
  if !collision then
    guards := guards ++ [zeroExtend sameTarget 63,
      zeroExtend (if transfer then .un .not (anyBit value) else anyBit value) 63,
      zeroExtend (if emptyInit then anyBit (scalarInput 25) else .un .not (anyBit (scalarInput 25))) 63,
      timestampGuard (scalarInput 124) stageClock]
    if transfer then guards := guards ++ [timestampGuard (scalarInput 129) stageClock,
      timestampGuard (scalarInput 134) stageClock,
      zeroExtend (unsignedLess (creationEntryWord 125) value) 63]
  if collision || emptyInit then
    guards := guards ++ [timestampGuard (scalarInput 139) stageClock,
      timestampGuard (scalarInput 144) stageClock]
    if !collision then guards := guards ++ [timestampGuard (scalarInput 1) stageClock]
  if entered then
    guards := guards ++ [borrow (scalarInput 145) (.const 1),carry (scalarInput 145),
      zeroExtend (.un .not (anyBit (.bin (scalarInput 145) .xor (scalarInput 4)))) 63,
      zeroExtend (.un .not (anyBit (.bin (scalarInput 145) .xor (scalarInput 28)))) 63,
      zeroExtend (.un .not (anyBit (scalarInput 28))) 63,
      borrow (scalarInput 148) stageClock,borrow (.const 1024) (scalarInput 147),
      timestampGuard (scalarInput 153) stageClock]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let zeros := Array.replicate 4 (constantWord 0)
  let emptyHash := (List.range 4).toArray.map
    (fun limb => constantWord ((creationEmptyCodeHash / 2^(64 * limb)) % 2^64))
  let creatorOwner := #[inputWord 12,inputWord 13,outputWord 2]
  let targetOwner := laneInputs 29 3
  let account := fun owner key time value => kvPort (constantWord 16) owner (outputWord 1)
    #[constantWord key,constantWord 0,constantWord 0,constantWord 0] time value
  let warm := fun time value => kvPort (constantWord 14) targetOwner (outputWord 1) zeros time
    #[value,constantWord 0,constantWord 0,constantWord 0]
  let created := fun time value => kvPort (constantWord 22) targetOwner (outputWord 1) zeros time
    #[value,constantWord 0,constantWord 0,constantWord 0]
  let mut receives := #[creationTargetPacket,storageJournalHead (inputWord 155) (inputWord 44),
    account targetOwner 2 (inputWord 41) (laneInputs 32 4),
    account targetOwner 1 (inputWord 42) (laneInputs 36 4),warm (inputWord 43) (inputWord 40)]
  let mut sends := #[storageJournalHead (outputWord 0) (outputWord 7),
    account targetOwner 2 (inputWord 2)
      (if collision then laneInputs 32 4 else #[constantWord 1,outputWord 60,outputWord 61,constantWord 1]),
    account targetOwner 1 (inputWord 2)
      (if collision then laneInputs 36 4 else chooseWords 62 (laneInputs 36 4) emptyHash),
    warm (inputWord 2) (constantWord 1)]
  if !collision then
    receives := receives.push (created (inputWord 124) (inputWord 123))
    sends := sends.push (created (inputWord 2) (constantWord 1))
    if transfer then
      receives := receives ++ #[account creatorOwner 0 (inputWord 129) (laneInputs 125 4),
        account targetOwner 0 (inputWord 134) (laneInputs 130 4)]
      sends := sends ++ #[account creatorOwner 0 (inputWord 2) (laneOutputs 40 4),
        account targetOwner 0 (inputWord 2) (laneOutputs 44 4)]
  let header := #[laneOutputs 24 4,laneOutputs 28 4,laneOutputs 28 4,
    laneOutputs 32 4,laneOutputs 36 4,laneOutputs 28 4]
  let undoKey := #[0,2,1,0,0,0]
  let previous := #[#[inputWord 40,constantWord 0,constantWord 0,constantWord 0],laneInputs 32 4,
    laneInputs 36 4,#[inputWord 123,constantWord 0,constantWord 0,constantWord 0],
    laneInputs 125 4,laneInputs 130 4]
  let selectors := #[3,17,4,5,17,17]
  let portIndices := #[inputWord 44,outputWord 8,outputWord 9,outputWord 10,outputWord 11,outputWord 12]
  for entry in [:6] do
    if entry = 0 || (!collision && (entry < 4 || transfer)) then
      let after := #[header[entry]!,#[constantWord undoKey[entry]!,constantWord 0,constantWord 0,constantWord 0],previous[entry]!]
      for cell in [:3] do
        let before := Array.replicate 4 (constantWord 0)
        let unconditional := entry = 1 || entry ≥ 4
        receives := receives.push (memory (8 + cell) (inputWord 0) (portIndices.getD entry (constantWord 0))
          (inputWord (117 + entry)) before)
        sends := sends.push (memory (8 + cell) (inputWord 0) (portIndices.getD entry (constantWord 0))
          (if unconditional then inputWord 2 else .select selectors[entry]! (inputWord 2) (inputWord (117 + entry)))
          (if unconditional then after[cell]! else chooseWords selectors[entry]! after[cell]! before))
  if collision || emptyInit then
    receives := receives ++ #[memory 4 (inputWord 4) (constantWord 0x101) (inputWord 139) (laneInputs 135 4),
      memory 4 (inputWord 4) (constantWord 0x3d) (inputWord 144) (laneInputs 140 4)]
    sends := sends ++ #[memory 4 (inputWord 4) (constantWord 0x101) (inputWord 2) zeros,
      memory 4 (inputWord 4) (constantWord 0x3d) (inputWord 2) zeros,
      #[constantWord 2,inputWord 11,inputWord 0,outputWord 0,inputWord 4,inputWord 5,inputWord 6,
        outputWord 15,inputWord 8,inputWord 9,inputWord 10]]
    if !collision then
      receives := receives.push (memory 3 (inputWord 4) (outputWord 23) (inputWord 1) zeros)
      sends := sends.push (memory 3 (inputWord 4) (outputWord 23) (inputWord 2) (laneOutputs 56 4))
  else
    receives := receives ++ #[#[constantWord 27,inputWord 145],
      memory 5 (inputWord 28) (constantWord 0) (inputWord 153) (laneInputs 149 4)]
    sends := sends ++ #[#[constantWord 27,outputWord 21],#[constantWord 25,inputWord 0,inputWord 145,constantWord 1],
      #[constantWord 2,outputWord 19,inputWord 0,outputWord 0,inputWord 145,inputWord 28,constantWord 1,
        outputWord 20,constantWord 0,inputWord 25,constantWord 0],
      memory 5 (inputWord 28) (constantWord 0) (inputWord 2) (laneInputs 149 4),
      #[constantWord 5,constantWord 0,inputWord 0,inputWord 145,inputWord 146,inputWord 148],
      #[constantWord 5,constantWord 3,inputWord 0,inputWord 145,inputWord 147,inputWord 148],
      #[constantWord 5,constantWord 4,inputWord 0,inputWord 145,constantWord 0x113,inputWord 148]]
    let cold := [(0x30,laneOutputs 56 4),(0x33,laneOutputs 52 4),(0x34,laneInputs 16 4),
      (0x36,zeros),(0x3d,zeros),(0x100,zeros),(0x101,zeros),(0x102,laneOutputs 48 4),(0x103,zeros),
      (0x104,#[outputWord 22,constantWord 0,constantWord 0,constantWord 0]),
      (0x110,#[inputWord 4,inputWord 5,inputWord 9,inputWord 6]),
      (0x111,#[outputWord 13,inputWord 8,inputWord 10,inputWord 11]),
      (0x112,#[constantWord 0,constantWord 0,outputWord 6,constantWord 1])]
    for (key,value) in cold do
      receives := receives.push (memory 4 (inputWord 145) (constantWord key) (constantWord 0) zeros)
      sends := sends.push (memory 4 (inputWord 145) (constantWord key) (inputWord 2) value)
  return {
    name := if collision then "creation_target_collision" else
      s!"creation_target_{if emptyInit then "empty" else "entered"}_{if transfer then "transfer" else "plain"}"
    circuit := ← lower (Array.replicate 156 64) expression
    receives
    sends
    zeroInputs := copyScalarBounds 31 32 ++ copyScalarBounds 35 1 ++ copyScalarBounds 40 1 ++
      (if collision then #[] else copyScalarBounds 123 1) ++
      (if entered then copyScalarBounds 146 21 ++ copyScalarBounds 147 11 else #[])
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def creationEntryWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← creationTargetEntry true false false]
  for emptyInit in [true,false] do
    for transfer in [false,true] do
      workers := workers.push (← creationTargetEntry false transfer emptyInit)
  return workers

end ZkEvm.Circuit
