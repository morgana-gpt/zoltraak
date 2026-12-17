import ZkEvm.Circuit.CopyOpcodes
import ZkEvm.Circuit.StorageJournal

/-! Account fields are declared KV records, separate from rollbackable
account warmth. Reads and cold-touch journal writes are inline ports. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

def accountJournalHead (frontier top : PortWord) : Array PortWord :=
  storageJournalHead frontier top

inductive AccountReadKind where
  | balance | codeSize | codeHash | selfBalance | pessimistic
  deriving DecidableEq

def AccountReadKind.byte : AccountReadKind → Nat
  | .balance => 0x31 | .codeSize => 0x3b | .codeHash => 0x3f
  | .selfBalance => 0x47 | .pessimistic => 0

/-- Variables 0–7 are hot control. Variables 8–17 contain code,
address operand, context, balance, metadata, raw hash, three reserved
journal-value slots (ignored), and the prior destination stack word. Scalars 18–31
contain timestamps, warmth, journal head, a reserved legacy next-dispatch
input and paid memory. The pooled source selector contributes only its byte.
The address operand is truncated to 160 bits, rather than range checked. -/
def accountReadOpcode (kind : AccountReadKind) (cold : Bool := false)
    (selfPessimistic : Bool := false) : Except String NamedCircuit := do
  let self := kind == .selfBalance
  let dynamic := kind == .pessimistic
  let exceptional := dynamic || selfPessimistic
  let journals := !self && (cold || dynamic)
  let previousJournalFrontier : BVExpr 64 := scalarInput 32
  let currentJournalClock : BVExpr 64 := scalarInput 3
  let context : BVExpr 256 := .var 10
  let address : BVExpr 160 := if self then .extract 0 160 context else .extract 0 160 (.var 9 : BVExpr 256)
  let generation : BVExpr 64 := .extract 160 64 context
  let metadata : BVExpr 256 := .var 12
  let balance : BVExpr 256 := .var 11
  let rawHash : BVExpr 256 := .var 13
  let nonce : BVExpr 64 := .extract 0 64 metadata
  let codeSize : BVExpr 64 := .extract 128 64 metadata
  let familyByte : BVExpr 8 := .extract 0 8 (scalarInput 30)
  let isBalance : BVExpr 1 := if dynamic then .un .not (anyBit (.bin familyByte .xor (.const 0x31)))
    else .const (if kind == .balance || self then 1 else 0)
  let isSize : BVExpr 1 := if dynamic then .un .not (anyBit (.bin familyByte .xor (.const 0x3b)))
    else .const (if kind == .codeSize then 1 else 0)
  let isHash : BVExpr 1 := if dynamic then .un .not (anyBit (.bin familyByte .xor (.const 0x3f)))
    else .const (if kind == .codeHash then 1 else 0)
  let warm : BVExpr 1 := if dynamic then .extract 0 1 (scalarInput 26)
    else .const (if cold then 0 else 1)
  let price := if self then scalarConstant 5 else
    scalarChoice warm (scalarConstant 100) (scalarConstant 2600)
  let baseFailed := BVExpr.bin (scalarLess remainingGas (scalarConstant (if self then 5 else 100))) .or
    (if self then .un .not (scalarLess stackHeight (scalarConstant 1024)) else
      .bin (scalarLess stackHeight (scalarConstant 1)) .or (scalarLess (scalarConstant 1024) stackHeight))
  let baseActive : BVExpr 1 := if exceptional then .un .not baseFailed else .const 1
  let performed : BVExpr 1 := if exceptional then
    .bin baseActive .and (.un .not (scalarLess remainingGas price)) else .const 1
  let balanceActive := BVExpr.bin performed .and (.bin isBalance .or isHash)
  let metadataActive := BVExpr.bin performed .and (.bin isSize .or isHash)
  let dead := BVExpr.un .not (.bin (anyBit balance) .or (.bin (anyBit nonce) .or (anyBit codeSize)))
  let hashActive := BVExpr.bin (.bin performed .and isHash) .and (.un .not dead)
  let journalActive := if journals then BVExpr.bin performed .and (.un .not warm) else .const 0
  let codeIsActive := performed
  let fetched := gated codeIsActive (instructionByte (.var 8) (scalarInput 4))
  let hashResult : BVExpr 256 := .bin rawHash .and (.replicate 256 (.un .not dead) rfl)
  let result := wordChoice isBalance balance (wordChoice isSize (zeroExtend codeSize 192) hashResult)
  let undo := undoHeader address generation 14
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract remainingGas price,
    (if self then add64 stackHeight (scalarConstant 1) else stackHeight),
    (if self then stackHeight else scalarSubtract stackHeight (scalarConstant 1)),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend baseActive 63,zeroExtend performed 63,zeroExtend codeIsActive 63,
    zeroExtend (.extract 128 32 address) 32,generation,
    zeroExtend journalActive 63,add64 (scalarInput 27) (scalarConstant 1),
    scalarChoice performed (scalarConstant 1) (zeroExtend warm 63),
    zeroExtend balanceActive 63,zeroExtend metadataActive 63,zeroExtend hashActive 63] ++
      wordLimbs result ++ wordLimbs undo ++ [zeroExtend familyByte 56]
  let mut guards := [carry (scalarInput 3),
    (if exceptional then borrow (scalarInput 3) (scalarConstant 1) else .const 0),
    gated performed (carry (scalarInput 4)),
    gated baseActive (timestampGuard (scalarInput 19) (scalarInput 3)),
    gated (if self then performed else baseActive)
      (timestampGuard (scalarInput (if self then 31 else 18)) (scalarInput 3)),
    gated balanceActive (timestampGuard (scalarInput 20) (scalarInput 3)),
    gated metadataActive (timestampGuard (scalarInput 21) (scalarInput 3)),
    gated hashActive (timestampGuard (scalarInput 22) (scalarInput 3)),
    gated codeIsActive (timestampGuard (scalarInput 24) (scalarInput 3))]
  if !self then guards := guards ++ [gated baseActive (timestampGuard (scalarInput 25) (scalarInput 3))]
  if journals then guards := guards ++ [journalFrontierGuard previousJournalFrontier currentJournalClock,
    gated journalActive (carry (scalarInput 27)),
    gated journalActive (timestampGuard (scalarInput 23) (scalarInput 3))]
  if exceptional then guards := guards ++ [zeroExtend (.bin performed .and (opcodeDefined fetched)) 63]
  else guards := guards ++ [zeroExtend baseFailed 63,zeroExtend (scalarLess remainingGas price) 63]
  if dynamic then guards := guards ++ [
    zeroExtend (.un .not (byteMember familyByte [0x31,0x3b,0x3f])) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ Array.replicate 10 256 ++ Array.replicate 14 64 ++
    (if journals then #[64] else #[])) expression
  let choose := fun selector yes no => PortWord.select selector yes no
  let owner := if self then #[inputWord 16,inputWord 17,outputWord 10]
    else #[inputWord 12,inputWord 13,outputWord 10]
  let contextWords := laneInputs 16 4
  let oldStack := if self then laneInputs 44 4 else laneInputs 12 4
  let code := laneInputs 8 4
  let label := if dynamic then outputWord 26 else constantWord kind.byte
  let mut receives := #[
    control label (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 59),
    memory 3 (inputWord 1) (outputWord 4) (inputWord (if self then 61 else 48)) oldStack,
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 49) contextWords,
    memory 5 (inputWord 2) (outputWord 5) (inputWord 54) code]
  let mut sends := #[
    control (if exceptional then constantWord 65536 else outputWord 6)
      (outputWord 0) (choose 8 (outputWord 1) (inputWord 4))
      (if exceptional then constantWord 0 else outputWord 2)
      (choose 8 (outputWord 3) (inputWord 6)) (inputWord 59),
    memory 3 (inputWord 1) (outputWord 4) (choose (if self then 8 else 7)
      (inputWord 3) (inputWord (if self then 61 else 48)))
      (chooseWords 8 (laneOutputs 18 4) oldStack),
    memory 4 (inputWord 1) (constantWord 0x102) (choose 7 (inputWord 3) (inputWord 49)) contextWords,
    memory 5 (inputWord 2) (outputWord 5) (choose 9 (inputWord 3) (inputWord 54)) code]
  for (needed, key, valueWord, timestampWord, activeOutput) in [
      (kind == .balance || self || kind == .codeHash || dynamic,0,20,50,15),
      (kind == .codeSize || kind == .codeHash || dynamic,2,24,51,16),
      (kind == .codeHash || dynamic,1,28,52,17)] do
    if needed then
      let record := fun time => kvPort (constantWord 16) owner (outputWord 11)
        #[constantWord key,constantWord 0,constantWord 0,constantWord 0] time (laneInputs valueWord 4)
      receives := receives.push (record (inputWord timestampWord))
      sends := sends.push (record (choose activeOutput (inputWord 3) (inputWord timestampWord)))
  if !self then
    let warmBefore := #[if dynamic then inputWord 56 else constantWord (if cold then 0 else 1),
      constantWord 0,constantWord 0,constantWord 0]
    let warmth := fun time value => kvPort (constantWord 14) owner (outputWord 11)
      (Array.replicate 4 (constantWord 0)) time value
    receives := receives.push (warmth (inputWord 55) warmBefore)
    sends := sends.push (warmth (choose 7 (inputWord 3) (inputWord 55))
      #[outputWord 14,constantWord 0,constantWord 0,constantWord 0])
  if journals then
    receives := receives.push (accountJournalHead (inputWord 62) (inputWord 57))
    sends := sends.push (accountJournalHead (outputWord 0) (choose 12 (outputWord 13) (inputWord 57)))
    for cell in [:3] do
      let before := Array.replicate 4 (constantWord 0)
      let after := if cell == 0 then laneOutputs 22 4 else Array.replicate 4 (constantWord 0)
      receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 57) (inputWord 53) before)
      sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 57)
        (choose 12 (inputWord 3) (inputWord 53)) (chooseWords 12 after before))
  return {
    name := if dynamic then opcodeFamilyComponentName #[0x31,0x3b,0x3f] "pessimistic" else
      opcodeComponentName kind.byte (if exceptional then "pessimistic" else s!"variant_{if cold then 2 else 1}")
    circuit
    zeroInputs := opcodeScalarBounds ++ (Array.range 31).map (· + 16 * 64 + 225) ++
      (Array.range 63).map (· + 27 * 64 + 1) ++
      (if dynamic then (Array.range 63).map (· + 56 * 64 + 1) else #[])
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def accountReadWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[]
  for kind in [AccountReadKind.balance, .codeSize, .codeHash] do
    for cold in [false,true] do result := result.push (← accountReadOpcode kind cold)
  result := result.push (← accountReadOpcode .pessimistic)
  result := result.push (← accountReadOpcode .selfBalance)
  result := result.push (← accountReadOpcode .selfBalance false true)
  return result

/-- EXTCODECOPY has no three-gas opcode base: its account access price
is followed by three gas per rounded copied word. -/
def externalCopyWordPrice (length : BVExpr 26) : BVExpr 64 :=
  scalarSubtract (copyOpcodePrice length) (scalarConstant 3)

/-- Variables 8–17 are code, account operand, destination, source,
length, context, account metadata and three reserved journal-value slots (ignored).
Scalars 18–33 are their timestamps, warmth, journal head, reserved legacy next dispatch,
paid memory and the expected pure memory-quote result. -/
def externalCodeCopyOpcode (mode : CopyOpcodeMode) (cold : Bool := false) :
    Except String NamedCircuit := do
  let empty := mode == .empty
  let grow := mode == .grow
  let pessimistic := mode == .pessimistic
  let journals := cold || pessimistic
  let previousJournalFrontier : BVExpr 64 := scalarInput 34
  let currentJournalClock : BVExpr 64 := scalarInput 3
  let variant := if empty then (if cold then 6 else 5) else
    if grow then (if cold then 4 else 3) else (if cold then 2 else 1)
  let address : BVExpr 160 := .extract 0 160 (.var 9 : BVExpr 256)
  let destinationWord : BVExpr 256 := .var 10
  let sourceWord : BVExpr 256 := .var 11
  let lengthWord : BVExpr 256 := if empty then .const 0 else .var 12
  let context : BVExpr 256 := .var 13
  let metadata : BVExpr 256 := .var 14
  let generation : BVExpr 64 := .extract 160 64 context
  let sourceOwner : BVExpr 64 := .extract 64 64 metadata
  let sourceSize : BVExpr 64 := .extract 128 64 metadata
  let sourceLow : BVExpr 64 := .extract 0 64 sourceWord
  let sourceHigh := anyBit (.extract 64 192 sourceWord)
  let length : BVExpr 26 := .extract 0 26 lengthWord
  let destination : BVExpr 26 := .extract 0 26 destinationWord
  let nonempty := anyBit lengthWord
  let oldMemory := zeroExtend (.extract 0 21 (scalarInput 30)) 43
  let warm : BVExpr 1 := if pessimistic then .extract 0 1 (scalarInput 27)
    else .const (if cold then 0 else 1)
  let accessPrice := scalarChoice warm (scalarConstant 100) (scalarConstant 2600)
  let price := add64 accessPrice (externalCopyWordPrice length)
  let baseFailed := BVExpr.bin (scalarLess remainingGas (scalarConstant 100)) .or
    (.bin (scalarLess stackHeight (scalarConstant 4)) .or
      (scalarLess (scalarConstant 1024) stackHeight))
  let baseActive : BVExpr 1 := if pessimistic then .un .not baseFailed else .const 1
  let lengthActive := if pessimistic then BVExpr.bin baseActive .and
    (.un .not (scalarLess remainingGas accessPrice)) else .const 1
  let priceFailed := scalarLess remainingGas price
  let priceActive := if pessimistic then BVExpr.bin baseActive .and (.un .not priceFailed) else .const 1
  let afterPrice := scalarSubtract remainingGas price
  let performed : BVExpr 1 := if pessimistic then .bin priceActive .and
    (.un .not (.extract 0 1 (scalarInput 33))) else .const 1
  let destinationActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin priceActive .and nonempty else .const 1
  let sourceActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin performed .and nonempty else .const 1
  let journalActive := if journals then BVExpr.bin performed .and (.un .not warm) else .const 0
  let instructionActive := performed
  let fetched := gated instructionActive (instructionByte (.var 8) (scalarInput 4))
  let insideSource := BVExpr.bin (.un .not sourceHigh) .and (scalarLess sourceLow sourceSize)
  let available := scalarSubtract sourceSize sourceLow
  let taken := scalarChoice (scalarLess available (zeroExtend length 38)) available (zeroExtend length 38)
  let valid := .extract 0 26 (gated insideSource taken)
  let sourceAddress := scalarChoice insideSource sourceLow sourceSize
  let rangeEnd : BVExpr 28 := .bin (.bin (zeroExtend destination 2) .add (zeroExtend length 2)) .add (.const 31)
  let required : BVExpr 23 := .extract 5 23 rangeEnd
  let memoryAfter := if pessimistic then scalarChoice performed (scalarInput 32) oldMemory
    else if grow then zeroExtend required 41 else oldMemory
  let launchActive : BVExpr 1 := if empty then .const 0 else
    if pessimistic then .bin performed .and nonempty else .const 1
  let undo := undoHeader address generation 14
  let ordinary := [
    add64 (scalarInput 3) (scalarConstant 1),add64 (scalarInput 4) (scalarConstant 1),
    scalarSubtract stackHeight (scalarConstant 4),afterPrice,memoryAfter,
    scalarSubtract stackHeight (scalarConstant 1),scalarSubtract stackHeight (scalarConstant 2),
    scalarSubtract stackHeight (scalarConstant 3),scalarSubtract stackHeight (scalarConstant 4),
    .shiftRight (scalarInput 4) (.const (5 : BitVec 8)),fetched,
    zeroExtend baseActive 63,zeroExtend lengthActive 63,zeroExtend destinationActive 63,
    zeroExtend sourceActive 63,zeroExtend sourceActive 63,zeroExtend performed 63,
    zeroExtend instructionActive 63,zeroExtend (.extract 128 32 address) 32,generation,
    zeroExtend journalActive 63,add64 (scalarInput 28) (scalarConstant 1),
    scalarChoice performed (scalarConstant 1) (zeroExtend warm 63),
    gated launchActive sourceOwner,gated launchActive sourceAddress,
    gated launchActive (zeroExtend destination 38),gated launchActive (zeroExtend length 38),
    gated launchActive (zeroExtend valid 38),gated priceActive afterPrice] ++ wordLimbs undo
  let mut guards := [carry (scalarInput 3),gated performed (carry (scalarInput 4)),
    gated baseActive (timestampGuard (scalarInput 18) (scalarInput 3)),
    gated lengthActive (timestampGuard (scalarInput 21) (scalarInput 3)),
    gated baseActive (timestampGuard (scalarInput 22) (scalarInput 3)),
    gated baseActive (timestampGuard (scalarInput 26) (scalarInput 3)),
    gated instructionActive (timestampGuard (scalarInput 25) (scalarInput 3))]
  if !empty then guards := guards ++ [
    gated destinationActive (timestampGuard (scalarInput 19) (scalarInput 3)),
    gated sourceActive (timestampGuard (scalarInput 20) (scalarInput 3)),
    gated sourceActive (timestampGuard (scalarInput 23) (scalarInput 3))]
  if journals then guards := guards ++ [journalFrontierGuard previousJournalFrontier currentJournalClock,
    gated journalActive (carry (scalarInput 28)),
    gated journalActive (timestampGuard (scalarInput 24) (scalarInput 3))]
  if pessimistic then guards := guards ++ [borrow (scalarInput 3) (scalarConstant 1),
    zeroExtend (.bin performed .and (opcodeDefined fetched)) 63,
    gated performed (zeroExtend (anyBit (.extract 26 230 lengthWord)) 63),
    gated (.bin performed .and nonempty) (zeroExtend (anyBit (.extract 26 230 destinationWord)) 63)]
  else
    guards := guards ++ [zeroExtend baseFailed 63,zeroExtend priceFailed 63]
    if !empty then guards := guards ++ [zeroExtend (.un .not (anyBit length)) 63]
    if mode == .within then guards := guards ++ [zeroExtend
      (unsignedLess (zeroExtend (.extract 0 21 (scalarInput 30)) 2) required) 63]
  let ⟨_, expression⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64 ++ Array.replicate 10 256 ++ Array.replicate 16 64 ++
    (if journals then #[64] else #[])) expression
  let choose := fun selector yes no => PortWord.select selector yes no
  let code := laneInputs 8 4
  let account := laneInputs 12 4
  let lengthValue := if empty then Array.replicate 4 (constantWord 0) else laneInputs 24 4
  let contextValue := laneInputs 28 4
  let owner := #[inputWord 12,inputWord 13,outputWord 18]
  let warmBefore := #[if pessimistic then inputWord 57 else constantWord (if cold then 0 else 1),
    constantWord 0,constantWord 0,constantWord 0]
  let warmth := fun time value => kvPort (constantWord 14) owner (outputWord 19)
    (Array.replicate 4 (constantWord 0)) time value
  let mut receives := #[
    control (constantWord 0x3c)
      (inputWord 3) (inputWord 4) (inputWord 5) (inputWord 6) (inputWord 60),
    memory 3 (inputWord 1) (outputWord 5) (inputWord 48) account,
    memory 3 (inputWord 1) (outputWord 8) (inputWord 51) lengthValue,
    memory 4 (inputWord 1) (constantWord 0x102) (inputWord 52) contextValue,
    memory 5 (inputWord 2) (outputWord 9) (inputWord 55) code,
    warmth (inputWord 56) warmBefore]
  let mut sends := #[
    memory 3 (inputWord 1) (outputWord 5) (choose 11 (inputWord 3) (inputWord 48)) account,
    memory 3 (inputWord 1) (outputWord 8) (choose 12 (inputWord 3) (inputWord 51)) lengthValue,
    memory 4 (inputWord 1) (constantWord 0x102) (choose 11 (inputWord 3) (inputWord 52)) contextValue,
    memory 5 (inputWord 2) (outputWord 9) (choose 17 (inputWord 3) (inputWord 55)) code,
    warmth (choose 11 (inputWord 3) (inputWord 56)) #[outputWord 22,constantWord 0,constantWord 0,constantWord 0]]
  if !empty then
    for (index, value, timestamp, active) in [(6,16,49,13),(7,20,50,14)] do
      receives := receives.push (memory 3 (inputWord 1) (outputWord index) (inputWord timestamp) (laneInputs value 4))
      sends := sends.push (memory 3 (inputWord 1) (outputWord index)
        (choose active (inputWord 3) (inputWord timestamp)) (laneInputs value 4))
    let metadataRecord := fun time => kvPort (constantWord 16) owner (outputWord 19)
      #[constantWord 2,constantWord 0,constantWord 0,constantWord 0] time (laneInputs 32 4)
    receives := receives.push (metadataRecord (inputWord 53))
    sends := sends.push (metadataRecord (choose 15 (inputWord 3) (inputWord 53)))
  if journals then
    receives := receives.push (accountJournalHead (inputWord 64) (inputWord 58))
    sends := sends.push (accountJournalHead (outputWord 0) (choose 20 (outputWord 21) (inputWord 58)))
    for cell in [:3] do
      let before := Array.replicate 4 (constantWord 0)
      let after := if cell == 0 then laneOutputs 29 4 else Array.replicate 4 (constantWord 0)
      receives := receives.push (memory (8 + cell) (inputWord 0) (inputWord 58) (inputWord 54) before)
      sends := sends.push (memory (8 + cell) (inputWord 0) (inputWord 58)
        (choose 20 (inputWord 3) (inputWord 54)) (chooseWords 20 after before))
  let postGas := if pessimistic then constantWord 0 else if grow then inputWord 61 else outputWord 3
  if empty then
    sends := sends.push (control (outputWord 10) (outputWord 0) (outputWord 1)
      postGas (outputWord 2) (outputWord 4))
  else
    sends := sends ++ #[
      #[constantWord 17,inputWord 0,inputWord 3,outputWord 0,constantWord 5,outputWord 23,outputWord 24,
        inputWord 1,outputWord 25,outputWord 26,outputWord 27,constantWord 0],
      #[constantWord 7,inputWord 0,inputWord 3,
        (if pessimistic then constantWord 65536 else outputWord 10),inputWord 1,inputWord 2,
        (choose 16 (outputWord 1) (inputWord 4)),postGas,
        (choose 16 (outputWord 2) (inputWord 6)),inputWord 7,outputWord 4]]
  let calls := if pessimistic || grow then #[{
    callee := if pessimistic then "memory_quote" else "memory_grow"
    arguments := #[outputWord 28,inputWord 60] ++ laneInputs 16 4 ++ laneInputs 24 4
    results := if pessimistic then #[inputWord 61,inputWord 62,inputWord 63]
      else #[inputWord 61,outputWord 4] : CircuitCall }] else #[]
  let mut bounds := opcodeScalarBounds ++ copyOpcodeInputBound 60 21 ++
    ((Array.range 31).map (· + 28 * 64 + 225)) ++ ((Array.range 63).map (· + 35 * 64 + 1))
  if pessimistic then bounds := bounds ++ copyOpcodeInputBound 57 1
  if !pessimistic && !empty then bounds := bounds ++
    ((Array.range 230).map (· + 16 * 64 + 26)) ++ ((Array.range 230).map (· + 24 * 64 + 26))
  return {
    name := opcodeComponentName 0x3c (if pessimistic then "pessimistic" else s!"variant_{variant}")
    circuit
    zeroInputs := bounds
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends
    calls }

/-- Only the sixteen new account opcode workers, with no baseline library. -/
def accountOpcodeWorkers : Except String (Array NamedCircuit) := do
  let mut result ← accountReadWorkers
  for mode in [CopyOpcodeMode.within, .grow, .empty] do
    for cold in [false,true] do result := result.push (← externalCodeCopyOpcode mode cold)
  result := result.push (← externalCodeCopyOpcode .pessimistic)
  return result

end ZkEvm.Circuit
