import ZkEvm.Circuit.AccountOpcodes
import ZkEvm.Circuit.StorageJournal

/-! CALL account resolution uses inline account/warmth/journal histories.
The first lookup precedes the child checkpoint. A delegated lookup runs at
the following clock, so a self-delegation sees the first lookup's warmth.
No second delegation is followed and no KV service component is introduced. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

/-- Four adjacent scalar inputs, low limb first. -/
def callResolutionInputWord (first : Nat) : BVExpr 256 :=
  .append (scalarInput (first + 3))
    (.append (scalarInput (first + 2))
      (.append (scalarInput (first + 1)) (scalarInput first) rfl) rfl) rfl

/-- The declared profile's native addresses are 1–17 and 256. -/
def callNativeTarget (address : BVExpr 160) : BVExpr 1 :=
  let low : BVExpr 9 := .extract 0 9 address
  .bin (.un .not (anyBit (.extract 9 151 address))) .and
    (.bin (.bin (anyBit low) .and (unsignedLess low (.const 18))) .or
      (.un .not (anyBit (.bin low .xor (.const 256)))))

/-- A packet's first 32 scalar inputs are the prepared CALL payload,
excluding its flag. Only clock, gas and the checked failure bit change. -/
def callResolutionPacket (flag clock gas failed : PortWord) : Array PortWord :=
  (#[flag] ++ laneInputs 0 32).set! 3 clock |>.set! 8 gas |>.set! 32 failed

/-- Input words0–31 are the prepared packet. Variables32–39 are balance,
metadata, immutable code properties, three reserved undo-value slots (ignored) and the parent's
old return descriptor/size. Scalars40–48 are their timestamps, warm bit and
trail top. The common journal timestamp authenticates all three zero-valued cells. -/
def callResolveTarget : Except String NamedCircuit := do
  let clock := scalarInput 2
  let incomingFailure : BVExpr 1 := .extract 0 1 (scalarInput 31)
  let lookupActive := BVExpr.un .not incomingFailure
  let context := callResolutionInputWord 12
  let address : BVExpr 160 := .extract 0 160 (callResolutionInputWord 16)
  let generation : BVExpr 64 := .extract 160 64 context
  let amount := callResolutionInputWord 23
  let hasValue := anyBit amount
  let isCall := BVExpr.un .not (anyBit (.bin (scalarInput 3) .xor (.const 0xf1)))
  let isStaticCall := BVExpr.un .not (anyBit (.bin (scalarInput 3) .xor (.const 0xfa)))
  let touchesTarget := BVExpr.bin isCall .or isStaticCall
  let balance : BVExpr 256 := .var 32
  let metadata : BVExpr 256 := .var 33
  let properties : BVExpr 256 := .var 34
  let warm : BVExpr 1 := .extract 0 1 (scalarInput 47)
  let dead := BVExpr.un .not (.bin (anyBit balance) .or
    (.bin (anyBit (.extract 0 64 metadata)) .or (anyBit (.extract 128 64 metadata))))
  let createsAccount := BVExpr.bin (.bin isCall .and hasValue) .and dead
  let accessPrice : BVExpr 32 := .bin (.const 100) .xor
    (.bin (.const (100 ^^^ 2600)) .and (.replicate 32 (.un .not warm) rfl))
  let valuePrice : BVExpr 32 := .bin (.const 9000) .and (.replicate 32 hasValue rfl)
  let creationPrice : BVExpr 32 := .bin (.const 25000) .and
    (.replicate 32 createsAccount rfl)
  let price := (rippleAdd (rippleAdd accessPrice valuePrice).1 creationPrice).1
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 7)
  let priceFailed := unsignedLess gas price
  let performed := BVExpr.bin lookupActive .and (.un .not priceFailed)
  let hasDelegate : BVExpr 1 := .extract 160 1 properties
  let originalNative := callNativeTarget address
  -- Empty code has no designation and no property record under handle0.
  -- Its authenticated size disables this read, so the unchanged input/output
  -- property ports cancel exactly instead of requiring a global empty anchor.
  let propertiesActive := BVExpr.bin
    (.bin performed .and (.un .not originalNative)) .and
    (anyBit (.extract 128 64 metadata))
  let delegated := BVExpr.bin propertiesActive .and hasDelegate
  let journalActive := BVExpr.bin performed .and (.un .not warm)
  let existing : BVExpr 1 := .extract 192 1 metadata
  let metadataEmpty := BVExpr.un .not (.bin (anyBit (.extract 0 64 metadata)) .or
    (anyBit (.extract 128 64 metadata)))
  let emptyMetadata := BVExpr.bin existing .and metadataEmpty
  let touchLookup := BVExpr.bin touchesTarget .and
    (.bin (.un .not hasValue) .and emptyMetadata)
  let balanceActive := BVExpr.bin lookupActive .and
    (.bin (.bin isCall .and hasValue) .or touchLookup)
  let emptyTouch := BVExpr.bin (.bin performed .and touchLookup) .and dead
  let native := BVExpr.bin performed .and originalNative
  let header := undoHeader address generation 14
  let delegateAddress : BVExpr 160 := .extract 0 160 properties
  let failed := BVExpr.bin incomingFailure .or priceFailed
  let ordinary := [add64 clock (scalarConstant 1),
    gated performed (zeroExtend (rippleSubtract gas price) 32),zeroExtend failed 63,
    zeroExtend delegated 63,gated performed (.extract 64 64 metadata),
    gated performed (.extract 128 64 metadata),zeroExtend native 63,
    zeroExtend journalActive 63,add64 (scalarInput 48) (scalarConstant 1),
    generation,zeroExtend (.extract 128 32 address) 32,zeroExtend lookupActive 63,
    scalarChoice performed (scalarConstant 1) (zeroExtend warm 63),
    zeroExtend balanceActive 63,zeroExtend propertiesActive 63] ++
    [scalarChoice delegated (.extract 0 64 properties) (zeroExtend emptyTouch 63),
     gated delegated (.extract 64 64 properties),
     gated delegated (zeroExtend (.extract 128 32 properties) 32)] ++ wordLimbs header
  let previousJournalFrontier : BVExpr 64 := scalarInput 49
  let guards := [journalFrontierGuard previousJournalFrontier clock,carry clock,
    gated balanceActive (timestampGuard (scalarInput 40) clock),
    gated lookupActive (timestampGuard (scalarInput 41) clock),
    gated propertiesActive (timestampGuard (scalarInput 42) clock),
    gated journalActive (timestampGuard (scalarInput 43) clock),
    gated lookupActive (timestampGuard (scalarInput 44) clock),
    gated lookupActive (timestampGuard (scalarInput 45) clock),
    gated lookupActive (timestampGuard (scalarInput 46) clock),
    gated journalActive (carry (scalarInput 48)),
    zeroExtend (.bin (.bin propertiesActive .and (.un .not hasDelegate)) .and
      (anyBit delegateAddress)) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 32 64 ++ Array.replicate 8 256 ++
    Array.replicate 9 64 ++ #[64]) expression
  let choose := fun selector yes no => PortWord.select selector yes no
  let owner := #[inputWord 16,inputWord 17,outputWord 10]
  let account := fun key time value => kvPort (constantWord 16) owner (outputWord 9)
    #[constantWord key,constantWord 0,constantWord 0,constantWord 0] time value
  let warmth := fun time value => kvPort (constantWord 14) owner (outputWord 9)
    (Array.replicate 4 (constantWord 0)) time value
  let mut receives := #[
    #[constantWord 28] ++ laneInputs 0 32,
    account 0 (inputWord 64) (laneInputs 32 4),
    account 2 (inputWord 65) (laneInputs 36 4),
    memory 7 (inputWord 37) (constantWord 0) (inputWord 66) (laneInputs 40 4),
    warmth (inputWord 68) #[inputWord 71,constantWord 0,constantWord 0,constantWord 0],
    memory 4 (inputWord 4) (constantWord 0x101) (inputWord 69) (laneInputs 56 4),
    memory 4 (inputWord 4) (constantWord 0x3d) (inputWord 70) (laneInputs 60 4),
    storageJournalHead (inputWord 73) (inputWord 72)]
  let packet := callResolutionPacket (choose 3 (constantWord 31) (constantWord 29))
    (outputWord 0) (outputWord 1) (outputWord 2) ++
      #[outputWord 4,outputWord 5,outputWord 6] ++ laneOutputs 15 3 ++ laneInputs 36 4
  let mut sends := #[packet,
    account 0 (choose 13 (inputWord 2) (inputWord 64)) (laneInputs 32 4),
    account 2 (choose 11 (inputWord 2) (inputWord 65)) (laneInputs 36 4),
    memory 7 (inputWord 37) (constantWord 0) (choose 14 (inputWord 2) (inputWord 66)) (laneInputs 40 4),
    warmth (choose 11 (inputWord 2) (inputWord 68))
      #[outputWord 12,constantWord 0,constantWord 0,constantWord 0],
    memory 4 (inputWord 4) (constantWord 0x101) (choose 11 (inputWord 2) (inputWord 69))
      (chooseWords 11 (Array.replicate 4 (constantWord 0)) (laneInputs 56 4)),
    memory 4 (inputWord 4) (constantWord 0x3d) (choose 11 (inputWord 2) (inputWord 70))
      (chooseWords 11 (Array.replicate 4 (constantWord 0)) (laneInputs 60 4)),
    storageJournalHead (outputWord 0) (choose 7 (outputWord 8) (inputWord 72))]
  for cell in [:3] do
    let before := Array.replicate 4 (constantWord 0)
    let after := if cell == 0 then laneOutputs 18 4 else Array.replicate 4 (constantWord 0)
    receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 72) (inputWord 67) before)
    sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 72)
      (choose 7 (inputWord 2) (inputWord 67)) (chooseWords 7 after before))
  return {
    name := "call_resolve_target"
    circuit
    receives
    sends
    -- The owned prefix channel already establishes packet widths/opcode.
    -- Check only the newly authenticated resource fields here.
    zeroInputs := copyScalarBounds 39 1 ++
      copyScalarBounds 42 33 ++ copyScalarBounds 43 0 ++ copyScalarBounds 71 1
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- Input words0–41 are the 43-word delegated packet without its flag.
Variables42–45 are selected metadata and three reserved undo-value slots (ignored).
Scalars46–50 are metadata/journal/warmth timestamps, warm bit and trail top. -/
def callResolveDelegate : Except String NamedCircuit := do
  let clock := scalarInput 2
  let context := callResolutionInputWord 12
  let address : BVExpr 160 := .extract 0 160 (callResolutionInputWord 35)
  let generation : BVExpr 64 := .extract 160 64 context
  let gas : BVExpr 32 := .extract 0 32 (scalarInput 7)
  let warm : BVExpr 1 := .extract 0 1 (scalarInput 49)
  let price : BVExpr 32 := .bin (.const 100) .xor
    (.bin (.const (100 ^^^ 2600)) .and (.replicate 32 (.un .not warm) rfl))
  let performed := BVExpr.un .not (unsignedLess gas price)
  let metadataActive := BVExpr.bin performed .and (.un .not (callNativeTarget address))
  let journalActive := BVExpr.bin performed .and (.un .not warm)
  let metadata : BVExpr 256 := .var 42
  let header := undoHeader address generation 14
  let ordinary := [add64 clock (scalarConstant 1),
    gated performed (zeroExtend (rippleSubtract gas price) 32),
    zeroExtend (.un .not performed) 63,zeroExtend journalActive 63,
    add64 (scalarInput 50) (scalarConstant 1),generation,
    zeroExtend (.extract 128 32 address) 32,zeroExtend metadataActive 63,
    gated metadataActive (.extract 64 64 metadata),gated metadataActive (.extract 128 64 metadata),
    scalarChoice performed (scalarConstant 1) (zeroExtend warm 63)] ++ wordLimbs header
  let previousJournalFrontier : BVExpr 64 := scalarInput 51
  let guards := [journalFrontierGuard previousJournalFrontier clock,carry clock,scalarInput 31,
    gated metadataActive (timestampGuard (scalarInput 46) clock),
    gated journalActive (timestampGuard (scalarInput 47) clock),
    timestampGuard (scalarInput 48) clock,
    gated journalActive (carry (scalarInput 50))]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 42 64 ++ Array.replicate 4 256 ++
    Array.replicate 5 64 ++ #[64]) expression
  let choose := fun selector yes no => PortWord.select selector yes no
  let owner := #[inputWord 35,inputWord 36,outputWord 6]
  let account := fun time => kvPort (constantWord 16) owner (outputWord 5)
    #[constantWord 2,constantWord 0,constantWord 0,constantWord 0] time (laneInputs 42 4)
  let warmth := fun time value => kvPort (constantWord 14) owner (outputWord 5)
    (Array.replicate 4 (constantWord 0)) time value
  let mut receives := #[#[constantWord 31] ++ laneInputs 0 42,
    account (inputWord 58),
    warmth (inputWord 60) #[inputWord 61,constantWord 0,constantWord 0,constantWord 0],
    storageJournalHead (inputWord 63) (inputWord 62)]
  let packet := callResolutionPacket (constantWord 29) (outputWord 0) (outputWord 1) (outputWord 2) ++
    #[outputWord 8,outputWord 9,constantWord 0,constantWord 0,constantWord 0,constantWord 0] ++
      laneInputs 38 4
  let mut sends := #[packet,account (choose 7 (inputWord 2) (inputWord 58)),
    warmth (inputWord 2) #[outputWord 10,constantWord 0,constantWord 0,constantWord 0],
    storageJournalHead (outputWord 0) (choose 3 (outputWord 4) (inputWord 62))]
  for cell in [:3] do
    let before := Array.replicate 4 (constantWord 0)
    let after := if cell == 0 then laneOutputs 11 4 else Array.replicate 4 (constantWord 0)
    receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 62) (inputWord 59) before)
    sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 62)
      (choose 3 (inputWord 2) (inputWord 59)) (chooseWords 3 after before))
  return {
    name := "call_resolve_delegate"
    circuit
    receives
    sends
    zeroInputs := copyScalarBounds 45 1 ++ copyScalarBounds 61 1
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def callResolutionWorkers : Except String (Array NamedCircuit) := do
  return #[← callResolveTarget,← callResolveDelegate]

end ZkEvm.Circuit
