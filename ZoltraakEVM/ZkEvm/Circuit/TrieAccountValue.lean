import ZkEvm.Circuit.TrieStorageValue
import ZkEvm.Circuit.CodeManifest

/-! Account terminals bind authenticated account payloads to execution's
masked account-field and lifecycle endpoints, then delegate storage work.
World deletion never requires raw final nonce/code/storage to be erased. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def trieAccountEmptyHash : BVExpr 256 :=
  .const (.ofNat 256 0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470)

/-- A28-word block is UID,ticket,size,clock,originalPathLength,path4,
valueOffset,valueLength,claim4,nonce,balance4,storageRoot4,codeHash4.
Account leaves are buffers; sourceKind0 and decoded role1 are literals. -/
def trieAccountLeafPacket (block : Nat) (flag clock : PortWord) : Array PortWord :=
  #[flag,inputWord 0,inputWord (block+1),inputWord block,inputWord (block+2),clock,
    constantWord 0,constantWord 3,inputWord (block+4)] ++ laneInputs (block+5) 4 ++
    #[inputWord (block+9),inputWord (block+10)] ++ laneInputs (block+11) 4 ++ #[constantWord 1]

def trieAccountValue (valueCase : TrieStorageValueCase) : Except String NamedCircuit := do
  let oldPresent := valueCase.oldPresent
  let newPresent := valueCase.newPresent
  let shared := valueCase == .sharedLeaf
  let oldCode := 33
  let newCode := 33 + (if oldPresent then 4 else 0)
  let rawFinal := newCode + (if newPresent then 4 else 0)
  let firstLeaf := rawFinal + (if newPresent then 0 else 12)
  let oldLeaf := firstLeaf
  let newLeaf := firstLeaf + (if oldPresent && !shared then 28 else 0)
  let blocks := if shared then [firstLeaf] else
    (if oldPresent then [oldLeaf] else []) ++ (if newPresent then [newLeaf] else [])
  let inputCount := firstLeaf+28*blocks.length
  let ownsBalance : BVExpr 1 := .extract 0 1 (scalarInput 12)
  let ownsHash : BVExpr 1 := .extract 1 1 (scalarInput 12)
  let ownsMetadata : BVExpr 1 := .extract 2 1 (scalarInput 12)
  let created : BVExpr 1 := .extract 0 1 (scalarInput 20)
  let destroyed : BVExpr 1 := .extract 0 1 (scalarInput 21)
  let touched : BVExpr 1 := .extract 0 1 (scalarInput 22)
  let sticky : BVExpr 1 := .extract 0 1 (scalarInput 23)
  let oldNonce := if oldPresent then scalarInput (oldLeaf+15) else (.const 0 : BVExpr 64)
  let oldBalance := if oldPresent then trieCodecEvmWord (oldLeaf+16) else (.const 0 : BVExpr 256)
  let oldSize := if oldPresent then scalarInput (oldCode+1) else (.const 0 : BVExpr 64)
  let finalSize := scalarInput (if newPresent then newCode+1 else rawFinal+10)
  let oldSizePositive := anyBit oldSize
  let finalSizePositive := anyBit finalSize
  let finalEmptyCode := BVExpr.bin ownsMetadata .and (.un .not finalSizePositive)
  -- Empty-code normalization binds the REAL79/16 histories. Shared leaves
  -- have one hash, so a final empty code also constrains that same old hash.
  let oldForceEmpty := BVExpr.bin ownsMetadata .and (.bin (.un .not oldSizePositive) .or
    (.bin (.un .not finalSizePositive) .and (if shared then .const 1 else .un .not ownsHash)))
  let oldHash := if oldPresent then trieCodecChoose oldForceEmpty trieAccountEmptyHash
    (trieCodecEvmWord (oldLeaf+24)) else trieAccountEmptyHash
  let candidateBalance := if newPresent then trieCodecEvmWord (newLeaf+16)
    else trieCodecEvmWord rawFinal
  let candidateNonce := scalarInput (if newPresent then newLeaf+15 else rawFinal+8)
  let candidateExists : BVExpr 1 := if newPresent then .const 1
    else .extract 0 1 (scalarInput (rawFinal+11))
  let candidateHash := if shared then oldHash else trieCodecChoose finalEmptyCode trieAccountEmptyHash
    (trieCodecEvmWord (if newPresent then newLeaf+24 else rawFinal+4))
  let finalBalance := trieCodecChoose ownsBalance candidateBalance oldBalance
  let finalHash := trieCodecChoose ownsHash candidateHash oldHash
  let finalNonce := trieCodecChoose ownsMetadata candidateNonce oldNonce
  let finalExists := trieCodecChoose ownsMetadata candidateExists (.const (if oldPresent then 1 else 0))
  let oldHandle := if oldPresent then gated oldSizePositive (scalarInput oldCode) else .const 0
  let finalHandle := gated finalSizePositive
    (scalarInput (if newPresent then newCode else rawFinal+9))
  let anyLifecycle := BVExpr.bin (.bin created .or destroyed) .or (.bin touched .or sticky)
  let touchedEmpty := BVExpr.bin ownsMetadata .and (.bin (.bin touched .or sticky) .and
    (.bin (.un .not (anyBit finalBalance)) .and
      (.bin (.un .not (anyBit finalNonce)) .and (.un .not finalSizePositive))))
  let finalPresence := BVExpr.bin finalExists .and (.un .not (.bin destroyed .or touchedEmpty))
  let oldManifestActive := BVExpr.bin ownsMetadata .and oldSizePositive
  let finalManifestActive := if newPresent then BVExpr.bin ownsMetadata .and finalSizePositive else .const 0
  let slotCount : BVExpr 32 := .extract 0 32 (scalarInput 24)
  -- Outputs0…16 are scalar port selectors/canonical fields;17…28 are
  -- oldHash4/finalHash4/finalBalance4. Metadata K/S follow at29/30;
  -- both restore their old value in an inactive exact pair. Clocks at31.
  let ordinary := [zeroExtend (.extract 0 32 (scalarInput 3)) 32,
    zeroExtend (.extract 0 32 (scalarInput 7)) 32,zeroExtend slotCount 32,
    zeroExtend ownsBalance 63,zeroExtend ownsHash 63,zeroExtend ownsMetadata 63,
    zeroExtend created 63,zeroExtend destroyed 63,zeroExtend touched 63,zeroExtend sticky 63,
    oldHandle,finalHandle,zeroExtend finalExists 63,finalNonce,
    zeroExtend oldManifestActive 63,zeroExtend finalManifestActive 63,zeroExtend (anyBit slotCount) 63] ++
    wordLimbs oldHash ++ wordLimbs finalHash ++ wordLimbs finalBalance ++
    [trieCodecChoose ownsMetadata finalHandle oldHandle,
      trieCodecChoose ownsMetadata finalSize oldSize] ++
    blocks.map (fun block => add64 (scalarInput (block+3)) (.const 1))
  let mut guards := [zeroExtend (.bin ownsHash .and (.un .not ownsMetadata)) 63,
    zeroExtend (.bin (.un .not ownsMetadata) .and anyLifecycle) 63,
    zeroExtend (.bin destroyed .and (.un .not created)) 63,
    zeroExtend (.bin finalPresence .xor (.const (if newPresent then 1 else 0))) 63] ++
    blocks.map (fun block => carry (scalarInput (block+3)))
  if valueCase == .distinctLeaves then guards := guards ++
    [zeroExtend (.un .not (anyBit (.bin (scalarInput oldLeaf) .xor (scalarInput newLeaf)))) 63]
  if oldPresent then guards := guards ++ (codeManifestReadGuards oldHandle oldSize
    (scalarInput (oldCode+2)) (scalarInput (oldCode+3))).map (gated oldManifestActive)
  if newPresent then guards := guards ++ (codeManifestReadGuards finalHandle finalSize
    (scalarInput (newCode+2)) (scalarInput (newCode+3))).map (gated finalManifestActive)
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zeros := Array.replicate 4 (constantWord 0)
  let owner := #[inputWord 5,inputWord 6,outputWord 1]
  let context := #[inputWord 0,constantWord 1,inputWord 1,inputWord 2,outputWord 0,inputWord 4,
    constantWord 64] ++ laneInputs 8 4 ++ #[constantWord 1] ++ Array.replicate 8 (constantWord 0)
  let oldCursor := trieStorageTerminalCursor oldPresent oldLeaf
  let newCursor := trieStorageTerminalCursor newPresent newLeaf
  let oldBalanceWords := if oldPresent then laneInputs (oldLeaf+16) 4 else zeros
  let oldMetadata := #[if oldPresent then inputWord (oldLeaf+15) else constantWord 0,
    outputWord 10,if oldPresent then inputWord (oldCode+1) else constantWord 0,
    constantWord (if oldPresent then 1 else 0)]
  let finalMetadata := #[outputWord 13,outputWord 29,outputWord 30,outputWord 12]
  let mut receives := #[trieWorkMessage context oldCursor newCursor]
  let mut sends := #[]
  for (key,selector,before,after) in [
      (0,3,oldBalanceWords,laneOutputs 25 4),
      (1,4,laneOutputs 17 4,laneOutputs 21 4),
      (2,5,oldMetadata,finalMetadata)] do
    let record := fun stamp value => kvPort (constantWord 16) owner (inputWord 4)
      #[constantWord key,constantWord 0,constantWord 0,constantWord 0] stamp value
    sends := sends.push (record (constantWord 0) before)
    receives := receives.push (record (.select selector (inputWord (13+key)) (constantWord 0))
      after)
  for key in [:4] do
    let record := fun stamp bit => kvPort (constantWord 22) owner (inputWord 4)
      #[constantWord key,constantWord 0,constantWord 0,constantWord 0] stamp
      #[bit,constantWord 0,constantWord 0,constantWord 0]
    sends := sends.push (record (constantWord 0) (constantWord 0))
    receives := receives.push (record (inputWord (16+key)) (outputWord (6+key)))
  for (block,index) in blocks.zipIdx do
    let isNew := newPresent && block == newLeaf && !shared
    let nonce := if isNew then outputWord 13 else inputWord (block+15)
    let balance := if isNew then laneOutputs 25 4 else laneInputs (block+16) 4
    let digest := if isNew then laneOutputs 21 4 else laneOutputs 17 4
    let history := fun stamp => #[constantWord 79,inputWord block,stamp,constantWord 1,nonce] ++
      balance ++ laneInputs (block+20) 4 ++ digest
    sends := sends ++ #[trieAccountLeafPacket block (constantWord 86) (inputWord (block+3)),
      history (constantWord 1)]
    receives := receives ++ #[trieAccountLeafPacket block (constantWord 80) (outputWord (31+index)),
      history (constantWord 0)]
  -- The inactive record is a cancelling pair on positive key1, never a
  -- declaration/read of namespace7/key0 delegation properties.
  let inactiveManifest := #[constantWord 1,constantWord 7,constantWord 0,constantWord 1,
    constantWord 0] ++ zeros
  for (code,handle,active,size,digest) in
      (if oldPresent then [(oldCode,10,14,inputWord (oldCode+1),laneOutputs 17 4)] else []) ++
      (if newPresent then [(newCode,11,15,inputWord (newCode+1),laneOutputs 21 4)] else []) do
    let record := fun stamp => chooseWords active
      (codeHashManifest (outputWord handle) size stamp digest) inactiveManifest
    receives := receives.push (record (inputWord (code+2)))
    sends := sends.push (record (inputWord (code+3)))
  let rootCursor := fun present block => if present then
    #[constantWord 1,constantWord 0,constantWord 0,constantWord 2] ++ laneInputs (block+20) 4
    else Array.replicate 8 (constantWord 0)
  let storageContext := #[inputWord 0,constantWord (if newPresent then 0 else 2)] ++ owner ++
    #[inputWord 4,constantWord 0] ++ zeros ++ #[outputWord 2] ++
    chooseWords 16 (laneInputs 25 4) zeros ++ chooseWords 16 (laneInputs 29 4) zeros
  let oldRoot := rootCursor oldPresent oldLeaf
  sends := sends.push (trieWorkMessage storageContext oldRoot
    (if newPresent then rootCursor true newLeaf else oldRoot))
  return {
    name := s!"trie_account_value_{valueCase.name}"
    circuit := ← lower (Array.replicate inputCount 64) expression
    receives
    sends
    calls := #[⟨"trie_hash_address",owner,laneInputs 8 4⟩]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieAccountValueWorkers : Except String (Array NamedCircuit) := do
  let mut components := #[]
  for valueCase in [TrieStorageValueCase.emptyEmpty,.emptyLeaf,.leafEmpty,.distinctLeaves,.sharedLeaf] do
    components := components.push (← trieAccountValue valueCase)
  return components

end ZkEvm.Circuit
