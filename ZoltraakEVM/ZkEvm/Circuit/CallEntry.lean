import ZkEvm.Circuit.CallOpcodes

/-! The owned resolved-call packet establishes its scalar widths and account
resolution. Entry checks newly read depth/balance records, forwards bounded
gas, allocates a fresh child owner and initializes its declared cold frame. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

def callInputWord (first : Nat) : BVExpr 256 :=
  .append (scalarInput (first + 3)) (.append (scalarInput (first + 2))
    (.append (scalarInput (first + 1)) (scalarInput first) rfl) rfl) rfl

def resolvedCallRecord (failure : Bool) (touchCandidate : Option Bool := none) : Array PortWord :=
  #[constantWord 29] ++ (Array.range 42).map fun word =>
    if word = 31 then constantWord (if failure then 1 else 0)
    else if word = 35 then match touchCandidate with
      | some touched => constantWord (if touched then 1 else 0)
      | none => inputWord word
    else inputWord word

def callEntryGeneration : BVExpr 64 := .extract 160 64 (callInputWord 12)
def callEntryOwner : BVExpr 160 := .extract 0 160 (callInputWord 12)
def callEntryAmount : BVExpr 256 := callInputWord 23

def callEntryBalance (owner : Array PortWord) (generation time : PortWord)
    (value : Array PortWord) : Array PortWord :=
  kvPort (constantWord 16) owner generation (Array.replicate 4 (constantWord 0)) time value

/-- Resolver failure retires the caller exceptionally without a child or
an allocator/stack service. Its halt record is the existing shared protocol. -/
def callEntryAbort : Except String NamedCircuit := do
  return {
    name := "call_entry_abort"
    circuit := ← lower (Array.replicate 42 64) (scalarInput 0)
    receives := #[resolvedCallRecord true]
    sends := #[#[constantWord 16,inputWord 0,inputWord 4,inputWord 2,constantWord 2,
      constantWord 0,constantWord 0,constantWord 0,constantWord 0]] }

/-- Extra words42/43 are depth/timestamp;44–47 sender balance;
48 its timestamp. The zero result slot and cleared returndata were already
bound by preparation/resolution, so a soft failure needs no second write. -/
def callEntrySoftFailure : Except String NamedCircuit := do
  let depth : BVExpr 11 := .extract 0 11 (scalarInput 42)
  let depthFailure := BVExpr.un .not (unsignedLess depth (.const 1024))
  let amountNonzero := anyBit callEntryAmount
  let balanceActive := BVExpr.bin (.un .not depthFailure) .and amountNonzero
  let balanceFailure := unsignedLess (callInputWord 44) callEntryAmount
  let failed := BVExpr.bin depthFailure .or (.bin balanceActive .and balanceFailure)
  let stipend : BVExpr 32 := storageSelect amountNonzero (.const 2300) (.const 0)
  let returned := rippleAdd (.extract 0 32 (scalarInput 7)) stipend
  let faultContinuation : BVExpr 1 := .extract 16 1 (scalarInput 11)
  let ordinary := [add64 (scalarInput 2) (scalarConstant 1),
    gated (.un .not faultContinuation) (zeroExtend returned.1 32),
    zeroExtend balanceActive 63,zeroExtend (.extract 128 32 callEntryOwner) 32,
    callEntryGeneration]
  let guards := [carry (scalarInput 2),
    zeroExtend (unsignedLess (.const 1024) depth) 63,
    zeroExtend (.un .not failed) 63,zeroExtend returned.2 63,
    timestampGuard (scalarInput 43) (scalarInput 2),
    gated balanceActive (timestampGuard (scalarInput 48) (scalarInput 2))]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let owner := #[inputWord 12,inputWord 13,outputWord 3]
  let balance := fun time => callEntryBalance owner (outputWord 4) time (laneInputs 44 4)
  return {
    name := "call_entry_soft_failure"
    circuit := ← lower (Array.replicate 49 64) expression
    zeroInputs := copyScalarBounds 42 11
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[resolvedCallRecord false,
      memory 4 (inputWord 4) (constantWord 0x104) (inputWord 43)
        #[inputWord 42,constantWord 0,constantWord 0,constantWord 0],
      balance (inputWord 48)]
    sends := #[#[constantWord 2,inputWord 11,inputWord 0,outputWord 0,inputWord 4,
        inputWord 5,inputWord 6,outputWord 1,inputWord 8,inputWord 9,inputWord 10],
      memory 4 (inputWord 4) (constantWord 0x104) (inputWord 2)
        #[inputWord 42,constantWord 0,constantWord 0,constantWord 0],
      balance (.select 2 (inputWord 2) (inputWord 48))] }

/-- Extra physical words49–58 inherit caller/value and timestamps;
59 fresh owner;60 RAM limit;61 stack limit;62 final clock;
63–66 first raw code word;67 code timestamp;68 reserved legacy child dispatch;
69 journal top;70–73 recipient balance;74 balance timestamp;75 metadata
 timestamp;76–111 nine reserved undo-value words (ignored);112–114 their coupled timestamps;
115 existing empty-deletion marker,116 its timestamp;117 sticky RIPEMD
marker,118 its timestamp. Touched variants reuse
the first reserved undo-value triple for their one possible append. -/
def callEntryEntered (transfers : Bool) (emptyCode : Bool := false) (touched : Bool := false)
    (wrapTouch : Bool := false) : Except String NamedCircuit := do
  let opcode : BVExpr 8 := .extract 0 8 (scalarInput 3)
  let isOpcode := fun byte => BVExpr.un .not (anyBit (.bin opcode .xor (.const (.ofNat 8 byte))))
  let delegate := isOpcode 0xf4
  let sameContext := BVExpr.bin delegate .or (isOpcode 0xf2)
  let target : BVExpr 160 := .extract 0 160 (callInputWord 16)
  let sameTarget := BVExpr.un .not (anyBit (.bin target .xor callEntryOwner))
  let amountNonzero := anyBit callEntryAmount
  let actualTransfer := BVExpr.bin (.bin (isOpcode 0xf1) .and amountNonzero) .and (.un .not sameTarget)
  let ripemdTouch := if touched then BVExpr.un .not (anyBit (.bin target .xor (.const 3))) else .const 0
  let metadataActive : BVExpr 1 := if transfers && !wrapTouch then
    .un .not (.extract 0 1 (scalarInput 41)) else .const 0
  let touchActive : BVExpr 1 := if touched || wrapTouch then
    .un .not (.extract 0 1 (scalarInput 115)) else .const 0
  let thirdActive := if wrapTouch then touchActive else metadataActive
  let depth : BVExpr 11 := .extract 0 11 (scalarInput 42)
  let stipend : BVExpr 32 := storageSelect amountNonzero (.const 2300) (.const 0)
  let available : BVExpr 32 := .extract 0 32 (scalarInput 7)
  let cap := rippleSubtract available (.shiftRight available (.const (6 : BitVec 8)))
  let requested : BVExpr 256 := callInputWord 19
  let requestedLow : BVExpr 32 := .extract 0 32 requested
  let requestedFits := BVExpr.un .not (anyBit (.extract 32 224 requested))
  let takeRequested := BVExpr.bin requestedFits .and (unsignedLess requestedLow cap)
  let forwarded := storageSelect takeRequested requestedLow cap
  let returnedGas := rippleAdd available stipend
  let childGas := rippleAdd forwarded stipend
  let retained := rippleSubtract available forwarded
  let childOwner := storageSelect sameContext callEntryOwner target
  let inheritedCaller : BVExpr 160 := .extract 0 160 (callInputWord 49)
  let childCaller := storageSelect delegate inheritedCaller callEntryOwner
  let childValue := wordChoice delegate (callInputWord 54) callEntryAmount
  let childStatic := BVExpr.bin (.extract 224 1 (callInputWord 12)) .or (isOpcode 0xfa)
  let childContext : BVExpr 256 := .append (.const (0 : BitVec 31))
    (.append childStatic (.append callEntryGeneration childOwner rfl) rfl) rfl
  let native : BVExpr 1 := .extract 0 1 (scalarInput 34)
  let hasExecution := BVExpr.bin native .or (anyBit (scalarInput 33))
  let codeIsActive := BVExpr.bin (.un .not native) .and (anyBit (scalarInput 33))
  let fetched := gated codeIsActive (instructionByte (callInputWord 63) (.const 0))
  let defined := opcodeDefined fetched
  let observesJournalHead := !(emptyCode && !transfers && !touched)
  let previousJournalFrontier : BVExpr 64 := scalarInput 119
  let currentJournalClock : BVExpr 64 := scalarInput 2
  let top := scalarInput 69
  let indexSecond := add64 top (.const 1)
  let indexThird := add64 indexSecond (.const 1)
  let headAfter := if transfers then add64 indexThird (zeroExtend thirdActive 63)
    else if touched then add64 top (zeroExtend touchActive 63) else top
  let senderAfter := if transfers then rippleSubtract (callInputWord 44) callEntryAmount else .const 0
  let recipientAfter := if transfers then (rippleAdd (callInputWord 70) callEntryAmount).1 else .const 0
  let wrapEmpty := BVExpr.un .not (.bin (anyBit recipientAfter) .or
    (.bin (anyBit (scalarInput 38)) .or (anyBit (scalarInput 40))))
  let senderHeader := if transfers then undoHeader callEntryOwner callEntryGeneration 16 else .const 0
  let targetHeader := if transfers then undoHeader target callEntryGeneration 16
    else if touched then undoHeader target callEntryGeneration 22 else .const 0
  let ordinary := [add64 (scalarInput 2) (.const 1),
    (if emptyCode then .const 0 else zeroExtend retained 32),
    (if emptyCode then .const 0 else zeroExtend childGas.1 32),
    (if emptyCode then .const 0 else zeroExtend (.extract 128 32 childOwner) 32),callEntryGeneration,
    zeroExtend amountNonzero 63,
    (if emptyCode then .const 0 else zeroExtend delegate 63),
    (if emptyCode then .const 0 else zeroExtend codeIsActive 63),
    (if emptyCode then .const 0 else zeroExtend native 63),
    (if emptyCode then .const 0 else scalarChoice defined fetched (.const 65536)),
    (if emptyCode then gated (.un .not (.extract 16 1 (scalarInput 11)))
      (zeroExtend returnedGas.1 32) else gated defined (zeroExtend childGas.1 32)),
    (if emptyCode then .const 0 else add64 (scalarInput 59) (.const 1)),
    (if emptyCode then .const 0 else zeroExtend (rippleAdd depth (.const 1)).1 53),
    scalarConstant (if transfers then 1 else 0),zeroExtend (if touched || wrapTouch then touchActive else metadataActive) 63,
    (if emptyCode && !transfers && !touched then .const 0 else headAfter),
    (if emptyCode then .const 0 else fetched),zeroExtend (.extract 128 32 callEntryOwner) 32] ++
    (if emptyCode then List.replicate 16 (.const 0) else
      wordLimbs (zeroExtend childOwner 96) ++ wordLimbs (zeroExtend childCaller 96) ++
      wordLimbs childValue ++ wordLimbs childContext) ++ wordLimbs senderAfter ++
    wordLimbs recipientAfter ++ wordLimbs senderHeader ++ wordLimbs targetHeader ++
    [(if transfers then indexSecond else .const 0),(if transfers then indexThird else .const 0),
      if emptyCode then zeroExtend (rippleSubtract (.extract 0 11 (scalarInput 8)) (.const 1)) 53 else .const 0]
  let mut guards := [carry (scalarInput 2),
    zeroExtend (.un .not (unsignedLess depth (.const 1024))) 63,
    zeroExtend (.bin amountNonzero .and (unsignedLess (callInputWord 44) callEntryAmount)) 63,
    zeroExtend (if emptyCode then returnedGas.2 else childGas.2) 63,
    timestampGuard (scalarInput 43) (scalarInput 2),
    gated amountNonzero (timestampGuard (scalarInput 48) (scalarInput 2)),
    zeroExtend (if transfers then .un .not actualTransfer else actualTransfer) 63,
    zeroExtend (if emptyCode then hasExecution else .un .not hasExecution) 63]
  if emptyCode then guards := guards ++ [timestampGuard (scalarInput 1) (scalarInput 2)]
  else guards := guards ++ [borrow (scalarInput 59) (.const 1),carry (scalarInput 59),
    zeroExtend (.un .not (anyBit (.bin (scalarInput 59) .xor (scalarInput 4)))) 63,
    borrow (scalarInput 62) (scalarInput 2),borrow (.const 1024) (scalarInput 61),
    gated delegate (timestampGuard (scalarInput 53) (scalarInput 2)),
    gated delegate (timestampGuard (scalarInput 58) (scalarInput 2)),
    gated delegate (zeroExtend (anyBit (.extract 160 96 (callInputWord 49))) 63),
    gated codeIsActive (timestampGuard (scalarInput 67) (scalarInput 2))]
  if transfers then guards := guards ++ [carry top,carry indexSecond,
    zeroExtend (if wrapTouch then .un .not wrapEmpty else wrapEmpty) 63,
    gated thirdActive (carry indexThird),
    timestampGuard (scalarInput 74) (scalarInput 2),
    gated metadataActive (timestampGuard (scalarInput 75) (scalarInput 2))] ++
    (List.range 3).map (fun entry => gated (if entry = 2 then thirdActive else .const 1)
      (timestampGuard (scalarInput (112 + entry)) (scalarInput 2)))
  if wrapTouch then guards := guards ++ [
    .bin (scalarInput 41) .xor (.const 1),
    timestampGuard (scalarInput 116) (scalarInput 2)]
  guards := guards ++ (if touched then [
    timestampGuard (scalarInput 116) (scalarInput 2),
    gated touchActive (carry top),
    gated touchActive (timestampGuard (scalarInput 112) (scalarInput 2)),
    gated ripemdTouch (timestampGuard (scalarInput 118) (scalarInput 2))] else [])
  guards := guards ++ (if observesJournalHead then
    [journalFrontierGuard previousJournalFrontier currentJournalClock] else [])
  let ordinary := ordinary ++ [zeroExtend ripemdTouch 63] ++
    (if wrapTouch then wordLimbs (undoHeader target callEntryGeneration 22) else [])
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 119 64 ++
    (if observesJournalHead then #[64] else #[])) expression
  let sender := #[inputWord 12,inputWord 13,outputWord 17]
  let recipient := laneInputs 16 3
  let zero := Array.replicate 4 (constantWord 0)
  let senderBalance := fun time value => callEntryBalance sender (outputWord 4) time value
  let targetBalance := fun time value => callEntryBalance recipient (outputWord 4) time value
  let targetMetadata := fun time value => kvPort (constantWord 16) recipient (outputWord 4)
    #[constantWord 2,constantWord 0,constantWord 0,constantWord 0] time value
  let ordinaryControl := #[constantWord 2,outputWord 9,inputWord 0,outputWord 0,
    inputWord 59,inputWord 32,constantWord 1,outputWord 10,constantWord 0,inputWord 33,constantWord 0]
  let nativeControl := #[constantWord 30,inputWord 0,inputWord 59,outputWord 0,
    inputWord 16,inputWord 17,inputWord 18,outputWord 2,constantWord 0,constantWord 0,constantWord 0]
  let mut receives := #[resolvedCallRecord false (some touched)] ++
    (if emptyCode && !transfers && !touched then #[] else #[storageJournalHead (inputWord 119) (inputWord 69)]) ++ #[
    memory 4 (inputWord 4) (constantWord 0x104) (inputWord 43)
      #[inputWord 42,constantWord 0,constantWord 0,constantWord 0],
    senderBalance (inputWord 48) (laneInputs 44 4)]
  let mut sends := (if emptyCode && !transfers && !touched then #[] else #[storageJournalHead (outputWord 0) (outputWord 15)]) ++ #[
    memory 4 (inputWord 4) (constantWord 0x104) (inputWord 2)
      #[inputWord 42,constantWord 0,constantWord 0,constantWord 0],
    senderBalance (.select 5 (inputWord 2) (inputWord 48))
      (if transfers then laneOutputs 34 4 else laneInputs 44 4)]
  if emptyCode then
    receives := receives.push (memory 3 (inputWord 4) (outputWord 52) (inputWord 1) zero)
    sends := sends ++ #[
      #[constantWord 2,inputWord 11,inputWord 0,outputWord 0,inputWord 4,inputWord 5,
        inputWord 6,outputWord 10,inputWord 8,inputWord 9,inputWord 10],
      memory 3 (inputWord 4) (outputWord 52) (inputWord 2)
        #[constantWord 1,constantWord 0,constantWord 0,constantWord 0]]
  else
    receives := receives ++ #[#[constantWord 27,inputWord 59],
      memory 4 (inputWord 4) (constantWord 0x33) (inputWord 53) (laneInputs 49 4),
      memory 4 (inputWord 4) (constantWord 0x34) (inputWord 58) (laneInputs 54 4),
      memory 5 (inputWord 32) (constantWord 0) (inputWord 67) (laneInputs 63 4)]
    sends := sends ++ #[
      (Array.range 11).map (fun word => PortWord.select 8
        (nativeControl.getD word (constantWord 0)) (ordinaryControl.getD word (constantWord 0))),
      #[constantWord 27,outputWord 11],#[constantWord 25,inputWord 0,inputWord 59],
      memory 4 (inputWord 4) (constantWord 0x33) (.select 6 (inputWord 2) (inputWord 53)) (laneInputs 49 4),
      memory 4 (inputWord 4) (constantWord 0x34) (.select 6 (inputWord 2) (inputWord 58)) (laneInputs 54 4),
      memory 5 (inputWord 32) (constantWord 0) (.select 7 (inputWord 2) (inputWord 67)) (laneInputs 63 4),
      #[constantWord 5,constantWord 0,inputWord 0,inputWord 59,inputWord 60,inputWord 62],
      #[constantWord 5,constantWord 3,inputWord 0,inputWord 59,inputWord 61,inputWord 62],
      #[constantWord 5,constantWord 4,inputWord 0,inputWord 59,constantWord 0x113,inputWord 62]]
    let cold := [
      (0x30,laneOutputs 18 4),(0x33,laneOutputs 22 4),(0x34,laneOutputs 26 4),
      (0x36,#[inputWord 28,constantWord 0,constantWord 0,constantWord 0]),(0x3d,zero),
      (0x100,#[inputWord 4,inputWord 27,inputWord 28,constantWord 0]),(0x101,zero),
      (0x102,laneOutputs 30 4),(0x103,zero),
      (0x104,#[outputWord 12,constantWord 0,constantWord 0,constantWord 0]),
      (0x110,#[inputWord 4,inputWord 5,inputWord 9,inputWord 6]),
      (0x111,#[outputWord 1,inputWord 8,inputWord 10,inputWord 11]),
      (0x112,#[inputWord 29,inputWord 30,inputWord 69,constantWord 0])]
    for (key,value) in cold do
      receives := receives.push (memory 4 (inputWord 59) (constantWord key) (constantWord 0) zero)
      sends := sends.push (memory 4 (inputWord 59) (constantWord key) (inputWord 2) value)
  if transfers then
    receives := receives.push (targetBalance (inputWord 74) (laneInputs 70 4))
    sends := sends.push (targetBalance (inputWord 2) (laneOutputs 38 4))
    if wrapTouch then
      let marker := fun time value => kvPort (constantWord 22) recipient (outputWord 4)
        #[constantWord 2,constantWord 0,constantWord 0,constantWord 0] time
        #[value,constantWord 0,constantWord 0,constantWord 0]
      receives := receives.push (marker (inputWord 116) (inputWord 115))
      sends := sends.push (marker (inputWord 2) (constantWord 1))
    else
      receives := receives.push (targetMetadata (inputWord 75) (laneInputs 38 4))
      sends := sends.push (targetMetadata (.select 14 (inputWord 2) (inputWord 75))
        #[inputWord 38,inputWord 39,inputWord 40,.select 14 (constantWord 1) (inputWord 41)])
    for entry in [:3] do
      let active := if entry = 2 then 14 else 13
      let index := if entry = 0 then inputWord 69 else outputWord (49 + entry)
      let after := #[if entry = 0 then laneOutputs 42 4
          else if entry = 2 && wrapTouch then laneOutputs 54 4 else laneOutputs 46 4,
        #[constantWord (if entry = 2 then 2 else 0),constantWord 0,constantWord 0,constantWord 0],
        if entry = 0 then laneInputs 44 4 else if entry = 1 then laneInputs 70 4
          else if wrapTouch then zero else laneInputs 38 4]
      for cell in [:3] do
        let before := Array.replicate 4 (constantWord 0)
        receives := receives.push (memory (8 + cell) (inputWord 0) index (inputWord (112 + entry)) before)
        sends := sends.push (memory (8 + cell) (inputWord 0) index
          (.select active (inputWord 2) (inputWord (112 + entry))) (chooseWords active after[cell]! before))
  if touched then
    let marker := fun time value => kvPort (constantWord 22) recipient (outputWord 4)
      #[constantWord 2,constantWord 0,constantWord 0,constantWord 0] time
      #[value,constantWord 0,constantWord 0,constantWord 0]
    receives := receives.push (marker (inputWord 116) (inputWord 115))
    sends := sends.push (marker (inputWord 2) (constantWord 1))
    let sticky := fun time value => kvPort (constantWord 22) recipient (outputWord 4)
      #[constantWord 3,constantWord 0,constantWord 0,constantWord 0] time
      #[value,constantWord 0,constantWord 0,constantWord 0]
    receives := receives.push (sticky (inputWord 118) (inputWord 117))
    sends := sends.push (sticky (.select 53 (inputWord 2) (inputWord 118))
      (.select 53 (constantWord 1) (inputWord 117)))
    let after := #[laneOutputs 46 4,
      #[constantWord 2,constantWord 0,constantWord 0,constantWord 0],zero]
    for cell in [:3] do
      let before := Array.replicate 4 (constantWord 0)
      receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 69) (inputWord 112) before)
      sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 69)
        (.select 14 (inputWord 2) (inputWord 112)) (chooseWords 14 after[cell]! before))
  return {
    name := if transfers then opcodeHelperName 0xf1
      s!"entry_{if emptyCode then "empty_" else ""}transfer{if wrapTouch then "_wrap_touch" else ""}"
      else s!"call_entry_{if emptyCode then "empty_" else ""}plain{if touched then "_touched" else ""}"
    circuit
    receives
    sends
    zeroInputs := copyScalarBounds 42 11 ++
      (if emptyCode then #[] else copyScalarBounds 60 21 ++ copyScalarBounds 61 11) ++
      (if touched then copyScalarBounds 115 1 ++ copyScalarBounds 117 1
       else if wrapTouch then copyScalarBounds 115 1 else #[])
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def callEntryWorkers : Except String (Array NamedCircuit) := do
  return #[← callEntryAbort,← callEntrySoftFailure,← callEntryEntered false,← callEntryEntered true,
    ← callEntryEntered false true,← callEntryEntered true true,
    ← callEntryEntered false false true,← callEntryEntered false true true,
    ← callEntryEntered true false false true,← callEntryEntered true true false true]

end ZkEvm.Circuit
