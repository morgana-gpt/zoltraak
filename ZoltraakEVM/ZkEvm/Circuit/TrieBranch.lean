import ZkEvm.Circuit.TrieAccount
import ZkEvm.Circuit.TrieReference
import ZkEvm.Circuit.NodeHash

/-! Authenticated branch-node parsing. Sixteen child references are decoded
through the shared pure codec and cached by field index. The seventeenth
field is the actual empty byte. Buffer reads preserve their immutable values;
literal views keep their bytes in the authenticated claim. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def trieBranchCursor (sourceKind : Nat)
    (size clock position fieldIndex liveCount : PortWord) : Array PortWord :=
  #[constantWord 74,inputWord 0,inputWord 1,inputWord 2,size,clock,position,
    fieldIndex,liveCount,constantWord sourceKind] ++ laneInputs 9 4

/-- Inputs: run,ticket,view,size,clock,headerSize,payloadSize,sourceKind,claim4.
Only the canonical list Ready73 form is consumed. This metadata step keeps
the clock; the field workers make the actual parsing progress. -/
def trieBranchBegin : Except String NamedCircuit := do
  let size : BVExpr 10 := .extract 0 10 (scalarInput 3)
  let headerSize : BVExpr 2 := .extract 0 2 (scalarInput 5)
  let payloadSize : BVExpr 10 := .extract 0 10 (scalarInput 6)
  let sourceKind : BVExpr 1 := .extract 0 1 (scalarInput 7)
  let extent : BVExpr 11 := .bin (zeroExtend payloadSize 1) .add (zeroExtend headerSize 9)
  let ordinary := [zeroExtend size 54,zeroExtend headerSize 62,
    zeroExtend payloadSize 54,zeroExtend sourceKind 63]
  let guards := [
    zeroExtend (unsignedLess (.const 532) size) 63,
    zeroExtend (unsignedLess payloadSize (.const 17)) 63,
    zeroExtend (.un .not (anyBit headerSize)) 63,
    zeroExtend (.bin extent .xor (zeroExtend size 1)) 53,
    zeroExtend (.bin sourceKind .and (unsignedLess (.const 31) size)) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "trie_branch_begin"
    circuit := ← lower (Array.replicate 12 64) expression
    receives := #[#[constantWord 73,inputWord 0,inputWord 1,inputWord 2,constantWord 0,
      outputWord 0,inputWord 4,outputWord 1,outputWord 2,constantWord 1,outputWord 3] ++ laneInputs 8 4]
    sends := #[#[constantWord 74,inputWord 0,inputWord 1,inputWord 2,outputWord 0,
      inputWord 4,outputWord 1,constantWord 0,constantWord 0,outputWord 3] ++ laneInputs 8 4]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Fixed byte of two supplied little-endian buffer words, inputs13…20. -/
def trieBranchBufferByte (position : Nat) : BVExpr 8 :=
  .extract (8*(position%8)) 8 (scalarInput (13+position/8))

/-- Field inputs0…12 are the cursor payload (sourceKind slot8 is reserved:
the worker binds its literal source kind). Buffer inputs13…20 are source
words,21…22 old timestamps,23…29 child-decoder results,30 cache closing stamp.
Literal inputs13…19 are decoder results and20 is the cache closing stamp. -/
def trieBranchField (buffer : Bool) (alignment : Fin 32 := 0) : Except String NamedCircuit := do
  let sourceKind := if buffer then 0 else 1
  let hints := if buffer then 23 else 13
  let closingStamp := hints+7
  let size : BVExpr 10 := .extract 0 10 (scalarInput 3)
  let position : BVExpr 10 := .extract 0 10 (scalarInput 5)
  let fieldIndex : BVExpr 5 := .extract 0 5 (scalarInput 6)
  let liveCount : BVExpr 5 := .extract 0 5 (scalarInput 7)
  let consumed : BVExpr 6 := .extract 0 6 (scalarInput hints)
  let referenceKind : BVExpr 2 := .extract 0 2 (scalarInput (hints+1))
  let inlineSize : BVExpr 5 := .extract 0 5 (scalarInput (hints+2))
  let nextPosition : BVExpr 10 := .bin position .add (zeroExtend consumed 4)
  let nextIndex : BVExpr 5 := .bin fieldIndex .add (.const 1)
  let nextLive : BVExpr 5 := .bin liveCount .add (zeroExtend (anyBit referenceKind) 4)
  let available := rippleSubtract size position
  let wordIndex : BVExpr 5 := .extract 5 5 position
  let nextWordIndex : BVExpr 5 := .bin wordIndex .add (.const 1)
  let span : BVExpr 7 := .bin (.const (.ofNat 7 alignment.val)) .add (zeroExtend consumed 1)
  let secondActive := unsignedLess (.const 32) span
  let literalWindow := trieAccountReadWindow 33 (trieCodecEvmWord 9)
    (zeroExtend (.extract 0 5 position) 1)
  let byteAt := fun byte => if buffer then trieBranchBufferByte (alignment.val+byte)
    else .extract (8*byte) 8 literalWindow
  let carriers := (List.range 5).map fun word =>
    (List.range 8).foldl (fun result byte =>
      let position := 8*word+byte
      if position < 33 then BVExpr.bin result .xor
        (.un (.rotateLeft (8*byte)) (zeroExtend (byteAt position) 56))
      else result) (.const (0 : BitVec 64))
  let metadata : BVExpr 7 := .append inlineSize referenceKind rfl
  let ordinary := [add64 (scalarInput 4) (.const 1),zeroExtend nextPosition 54,
    zeroExtend nextIndex 59,zeroExtend nextLive 59,zeroExtend available 54,
    zeroExtend wordIndex 59,zeroExtend nextWordIndex 59,zeroExtend secondActive 63,
    zeroExtend size 54,zeroExtend position 54,zeroExtend fieldIndex 59,zeroExtend liveCount 59] ++
    carriers ++ [zeroExtend metadata 57]
  let guards := [
    zeroExtend (unsignedLess (.const (if buffer then 532 else 31)) size) 63,
    zeroExtend (.un .not (unsignedLess position size)) 63,
    zeroExtend (.un .not (unsignedLess fieldIndex (.const 16))) 63,
    zeroExtend (unsignedLess fieldIndex liveCount) 63,
    zeroExtend (unsignedLess size nextPosition) 63,
    carry (scalarInput 4)] ++
    (if buffer then [
      zeroExtend (.bin (.extract 0 5 position) .xor (.const (.ofNat 5 alignment.val))) 59,
      timestampGuard (scalarInput 21) (scalarInput 4),
      gated secondActive (timestampGuard (scalarInput 22) (scalarInput 4))] else [])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let mut receives := #[trieBranchCursor sourceKind (outputWord 8) (inputWord 4)
    (outputWord 9) (outputWord 10) (outputWord 11)]
  let mut sends := #[trieBranchCursor sourceKind (outputWord 8) (outputWord 0)
    (outputWord 1) (outputWord 2) (outputWord 3)]
  if buffer then
    for word in [:2] do
      let record := fun stamp => memory 20 (inputWord 2) (outputWord (5+word)) stamp
        (laneInputs (13+4*word) 4)
      receives := receives.push (record (inputWord (21+word)))
      sends := sends.push (record (if word = 0 then inputWord 4
        else .select 7 (inputWord 4) (inputWord 22)))
  let payload := laneInputs (hints+3) 4
  let metadataWords := #[outputWord 17,constantWord 0,constantWord 0,constantWord 0]
  for (space,value) in [(23,payload),(24,metadataWords)] do
    let record := fun stamp => memory space (inputWord 2) (outputWord 10) stamp value
    sends := sends.push (record (constantWord 0))
    receives := receives.push (record (inputWord closingStamp))
  return {
    name := if buffer then s!"trie_branch_field_buffer_{alignment.val}" else "trie_branch_field_literal"
    circuit := ← lower (Array.replicate (closingStamp+1) 64) expression
    receives
    sends
    calls := #[⟨"trie_child_reference_decode",#[outputWord 4] ++ laneOutputs 12 5,laneInputs hints 7⟩]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Finish inputs0…12 are the cursor payload. The buffer form additionally
takes its one source word at13…16 and its previous timestamp at17. -/
def trieBranchFinish (buffer : Bool) : Except String NamedCircuit := do
  let sourceKind := if buffer then 0 else 1
  let size : BVExpr 10 := .extract 0 10 (scalarInput 3)
  let position : BVExpr 10 := .extract 0 10 (scalarInput 5)
  let fieldIndex : BVExpr 5 := .extract 0 5 (scalarInput 6)
  let liveCount : BVExpr 5 := .extract 0 5 (scalarInput 7)
  let endPosition : BVExpr 11 := .bin (zeroExtend position 1) .add (.const 1)
  let wordIndex : BVExpr 5 := .extract 5 5 position
  let source := trieCodecEvmWord (if buffer then 13 else 9)
  let lastByte := trieAccountReadWindow 1 source (zeroExtend (.extract 0 5 position) 1)
  let ordinary := [add64 (scalarInput 4) (.const 1),zeroExtend size 54,
    zeroExtend position 54,zeroExtend fieldIndex 59,zeroExtend liveCount 59,
    zeroExtend wordIndex 59]
  let guards := [
    zeroExtend (unsignedLess (.const (if buffer then 532 else 31)) size) 63,
    zeroExtend (.bin fieldIndex .xor (.const 16)) 59,
    zeroExtend (unsignedLess liveCount (.const 2)) 63,
    zeroExtend (unsignedLess (.const 16) liveCount) 63,
    zeroExtend (.bin endPosition .xor (zeroExtend size 1)) 53,
    zeroExtend (.bin lastByte .xor (.const 0x80)) 56,
    carry (scalarInput 4)] ++
    (if buffer then [timestampGuard (scalarInput 17) (scalarInput 4)] else [])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let mut receives := #[trieBranchCursor sourceKind (outputWord 1) (inputWord 4)
    (outputWord 2) (outputWord 3) (outputWord 4)]
  let mut sends := #[#[constantWord 76,inputWord 0,inputWord 1,inputWord 2,outputWord 1,
    outputWord 0,constantWord sourceKind,constantWord 1,constantWord 0] ++
    Array.replicate 6 (constantWord 0) ++ laneInputs 9 4]
  if buffer then
    let record := fun stamp => memory 20 (inputWord 2) (outputWord 5) stamp (laneInputs 13 4)
    receives := receives.push (record (inputWord 17))
    sends := sends.push (record (inputWord 4))
  return {
    name := if buffer then "trie_branch_finish_buffer" else "trie_branch_finish_literal"
    circuit := ← lower (Array.replicate (if buffer then 18 else 13) 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieBranchWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← trieBranchBegin]
  for alignment in List.finRange 32 do workers := workers.push (← trieBranchField true alignment)
  return workers ++ #[← trieBranchField false,← trieBranchFinish true,← trieBranchFinish false]

end ZkEvm.Circuit
