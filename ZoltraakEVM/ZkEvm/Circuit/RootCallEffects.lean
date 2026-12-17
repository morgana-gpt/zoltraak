import ZkEvm.Circuit.RootCallResolution

/-! Message effects precede every EVM visit and are the first undo append.
The owned root prefix supplies head0, unused journal cells and lifecycle
T/R0; transaction-prelude nonce/authorization/warm effects are outside it. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

def rootEffectRecord (incoming : Bool) (clock : PortWord)
    (zeroValue : Bool := false) (sameTarget : Bool := false) (touched : Bool := false) : Array PortWord := Id.run do
  let mut packet := rootCallAdvance (if incoming then .callEffects else .frameInit) clock
  packet := packet.set! 27 (constantWord (if incoming && touched then 1 else 0))
  if zeroValue then
    for i in [:4] do packet := packet.set! (13+i) (constantWord 0)
  if sameTarget then
    for i in [:3] do packet := packet.set! (10+i) (inputWord (6+i))
  return packet

/-- Add an initial undo record. Inactive records cancel exact0/zero pairs.
Root callers use literal fresh indices and the actual root run at input1. -/
def rootFreshUndo (index clock : PortWord) (active : Nat) (header key before : Array PortWord) :
    Array (Array PortWord) × Array (Array PortWord) := Id.run do
  let zero := Array.replicate 4 (constantWord 0)
  let mut receives := #[]
  let mut sends := #[]
  for cell in [:3] do
    let after := if cell == 0 then header else if cell == 1 then key else before
    receives := receives.push (memory (8+cell) (inputWord 1) index (constantWord 0) zero)
    sends := sends.push (memory (8+cell) (inputWord 1) index (.select active clock (constantWord 0))
      (chooseWords active after zero))
  return (receives,sends)

def rootCallZeroPlain : Except String NamedCircuit := do
  return {
    name := "root_call_zero_plain"
    circuit := ← lower (Array.replicate 27 64) (scalarInput 4)
    receives := #[rootEffectRecord true (inputWord 4) true]
    sends := #[rootEffectRecord false (inputWord 4) true] }

/-- Positive distinct transfer. Wrap-empty uses the same two balance
journals but substitutes T for the unused existence journal. Positive
AddBalance never sets sticky R, including at address3. Extras27..30 sender
balance,31..34 target balance,35..38 target metadata,39..41 their stamps. -/
def rootCallTransfer (wrapTouch : Bool) : Except String NamedCircuit := do
  let clock := scalarInput 4
  let amount := callResolutionInputWord 12
  let sender := callResolutionInputWord 27
  let recipient := callResolutionInputWord 31
  let metadata := callResolutionInputWord 35
  let metadataActive : BVExpr 1 := if wrapTouch then .const 0 else .un .not (.extract 192 1 metadata)
  let recipientAfter := (rippleAdd recipient amount).1
  let emptyAfter := BVExpr.un .not (.bin (anyBit recipientAfter) .or
    (.bin (anyBit (.extract 0 64 metadata)) .or (anyBit (.extract 128 64 metadata))))
  let thirdActive : BVExpr 1 := if wrapTouch then .const 1 else metadataActive
  let headerSender := undoHeader (rootEntryAddress 6) (scalarInput 2) 16
  let headerTarget := undoHeader (rootEntryAddress 9) (scalarInput 2) 16
  let headerThird := undoHeader (rootEntryAddress 9) (scalarInput 2) (if wrapTouch then 22 else 16)
  let ordinary := [add64 clock (.const 1),.const 1,zeroExtend thirdActive 63,
    add64 (.const 2) (zeroExtend thirdActive 63)] ++
    wordLimbs (rippleSubtract sender amount) ++ wordLimbs recipientAfter ++
    wordLimbs headerSender ++ wordLimbs headerTarget ++ wordLimbs headerThird
  let previousJournalFrontier : BVExpr 64 := scalarInput 42
  let guards := [journalFrontierGuard previousJournalFrontier clock,carry clock,timestampGuard (scalarInput 39) clock,
    timestampGuard (scalarInput 40) clock,timestampGuard (scalarInput 41) clock,
    zeroExtend (.un .not (anyBit amount)) 63,zeroExtend (unsignedLess sender amount) 63,
    zeroExtend (.un .not (anyBit (.bin (rootEntryAddress 6) .xor (rootEntryAddress 9)))) 63,
    zeroExtend (if wrapTouch then .un .not emptyAfter else emptyAfter) 63] ++
    (if wrapTouch then [.bin (scalarInput 38) .xor (.const 1)] else [])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zero := Array.replicate 4 (constantWord 0)
  let key := fun index => #[constantWord index,constantWord 0,constantWord 0,constantWord 0]
  let account := fun owner index stamp value => kvPort (constantWord 16) owner (inputWord 2) (key index) stamp value
  let senderBalance := account (laneInputs 6 3) 0
  let targetBalance := account (laneInputs 9 3) 0
  let targetMetadata := account (laneInputs 9 3) 2
  let touch := fun stamp value => kvPort (constantWord 22) (laneInputs 9 3) (inputWord 2) (key 2) stamp value
  let mut receives := #[rootEffectRecord true (inputWord 4),#[constantWord 21,inputWord 1,inputWord 42,constantWord 0],
    senderBalance (inputWord 39) (laneInputs 27 4),targetBalance (inputWord 40) (laneInputs 31 4),
    targetMetadata (inputWord 41) (laneInputs 35 4)]
  let afterMetadata := #[inputWord 35,inputWord 36,inputWord 37,constantWord 1]
  let mut sends := #[rootEffectRecord false (outputWord 0),#[constantWord 21,inputWord 1,outputWord 0,outputWord 3],
    senderBalance (inputWord 4) (laneOutputs 4 4),targetBalance (inputWord 4) (laneOutputs 8 4),
    targetMetadata (inputWord 4) (if wrapTouch then laneInputs 35 4 else chooseWords 2 afterMetadata (laneInputs 35 4))]
  let (r0,s0) := rootFreshUndo (constantWord 0) (inputWord 4) 1 (laneOutputs 12 4) (key 0) (laneInputs 27 4)
  let (r1,s1) := rootFreshUndo (constantWord 1) (inputWord 4) 1 (laneOutputs 16 4) (key 0) (laneInputs 31 4)
  let (r2,s2) := rootFreshUndo (constantWord 2) (inputWord 4) 2 (laneOutputs 20 4)
    (key 2) (if wrapTouch then zero else laneInputs 35 4)
  receives := receives ++ r0 ++ r1 ++ r2
  sends := sends ++ s0 ++ s1 ++ s2
  if wrapTouch then
    receives := receives.push (touch (constantWord 0) zero)
    sends := sends.push (touch (inputWord 4) (key 1))
  return {
    name := if wrapTouch then "root_call_value_wrap_touch" else "root_call_value_distinct"
    circuit := ← lower (Array.replicate 43 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- A positive self transfer authenticates funding but changes no account
value. Reconstruct the target from the caller on BOTH owned91 packets. -/
def rootCallValueSelf : Except String NamedCircuit := do
  let clock := scalarInput 4
  let amount := callResolutionInputWord 12
  let balance := callResolutionInputWord 27
  let guards := [carry clock,timestampGuard (scalarInput 31) clock,
    zeroExtend (.un .not (anyBit amount)) 63,zeroExtend (unsignedLess balance amount) 63]
  let ⟨_,expression⟩ := packWords (add64 clock (.const 1) :: guards)
  let balancePort := fun stamp => kvPort (constantWord 16) (laneInputs 6 3) (inputWord 2)
    (Array.replicate 4 (constantWord 0)) stamp (laneInputs 27 4)
  return {
    name := "root_call_value_self"
    circuit := ← lower (Array.replicate 32 64) expression
    receives := #[rootEffectRecord true (inputWord 4) false true,balancePort (inputWord 31)]
    sends := #[rootEffectRecord false (outputWord 0) false true,balancePort (inputWord 4)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64) }

/-- The genuine zero-value empty-touch candidate is the resolver's owned
fact. Existing empty accounts journal T only; original absent native
accounts journal E and T. Sticky R is set only for genuine zero address3
TouchBalance, and deliberately has no undo entry. Extras27..30 are actual
metadata,31 its last stamp; all T/R histories are fresh at this prefix. -/
def rootCallZeroTouch : Except String NamedCircuit := do
  let clock := scalarInput 4
  let metadataActive := BVExpr.un .not (.extract 0 1 (scalarInput 30))
  let sticky := BVExpr.un .not (anyBit (.bin (rootEntryAddress 9) .xor (.const 3)))
  let ordinary := [add64 clock (.const 1),.const 1,zeroExtend metadataActive 63,
    zeroExtend sticky 63,add64 (.const 1) (zeroExtend metadataActive 63)] ++
    wordLimbs (undoHeader (rootEntryAddress 9) (scalarInput 2) 16) ++
    wordLimbs (undoHeader (rootEntryAddress 9) (scalarInput 2) 22)
  let previousJournalFrontier : BVExpr 64 := scalarInput 32
  let guards := [journalFrontierGuard previousJournalFrontier clock,carry clock,timestampGuard (scalarInput 31) clock]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let key := fun index => #[constantWord index,constantWord 0,constantWord 0,constantWord 0]
  let zero := Array.replicate 4 (constantWord 0)
  let metadata := fun stamp value => kvPort (constantWord 16) (laneInputs 9 3) (inputWord 2) (key 2) stamp value
  let lifecycle := fun index stamp value => kvPort (constantWord 22) (laneInputs 9 3) (inputWord 2) (key index) stamp value
  let (r0,s0) := rootFreshUndo (constantWord 0) (inputWord 4) 2 (laneOutputs 5 4) (key 2) (laneInputs 27 4)
  let (r1,s1) := rootFreshUndo (outputWord 2) (inputWord 4) 1 (laneOutputs 9 4) (key 2) zero
  return {
    name := "root_call_zero_touch"
    circuit := ← lower (Array.replicate 33 64) expression
    receives := #[rootEffectRecord true (inputWord 4) true false true,
      #[constantWord 21,inputWord 1,inputWord 32,constantWord 0],metadata (inputWord 31) (laneInputs 27 4),
      lifecycle 2 (constantWord 0) zero,lifecycle 3 (constantWord 0) zero] ++ r0 ++ r1
    sends := #[rootEffectRecord false (outputWord 0) true,
      #[constantWord 21,inputWord 1,outputWord 0,outputWord 4],
      metadata (inputWord 4) (chooseWords 2 #[inputWord 27,inputWord 28,inputWord 29,constantWord 1] (laneInputs 27 4)),
      lifecycle 2 (inputWord 4) (key 1),
      lifecycle 3 (.select 3 (inputWord 4) (constantWord 0)) (chooseWords 3 (key 1) zero)] ++ s0 ++ s1
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootCallEffectsWorkers : Except String (Array NamedCircuit) := do
  return #[← rootCallZeroPlain,← rootCallZeroTouch,← rootCallTransfer false,
    ← rootCallTransfer true,← rootCallValueSelf]

end ZkEvm.Circuit
