import ZkEvm.Circuit.TrieSharedBranch

/-! Split two distinct authenticated branch views. Every field is checked:
unselected fields must have identical references; selected fields become
paired child work. Equality is linked by whole reference-history tuples. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Context0…19, old view20, new view21. Distinct view IDs keep each
readonly reference's single0→1 traversal visit separate. -/
def trieBranchPairBegin : Except String NamedCircuit := do
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let count : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let ordinary := [zeroExtend depth 57,zeroExtend count 32]
  let guards := [zeroExtend (.un .not (unsignedLess depth (.const 64))) 63,
    zeroExtend (.un .not (anyBit (.bin (scalarInput 20) .xor (scalarInput 21)))) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := trieWorkContext (outputWord 0) (laneInputs 7 4)
    (outputWord 1) (laneInputs 12 4) (laneInputs 16 4)
  return {
    name := "trie_branch_pair_begin"
    circuit := ← lower (Array.replicate 22 64) expression
    receives := #[trieWorkMessage context (trieWorkBranchCursor (inputWord 20))
      (trieWorkBranchCursor (inputWord 21))]
    sends := #[#[constantWord 83] ++ context ++
      #[inputWord 20,inputWord 21,constantWord 0,outputWord 1]]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Context0…19, old/new view20…21, digit22, remaining count23,
one shared reference kind24,size25,payload26…29. Using the same reference
fields on both reads establishes exact unselected-frontier equality. -/
def trieBranchPairSkip : Except String NamedCircuit := do
  let digit : BVExpr 5 := .extract 0 5 (scalarInput 22)
  let ordinary := [zeroExtend digit 59,zeroExtend (.bin digit .add (.const 1)) 59]
  let guards := [zeroExtend (.un .not (unsignedLess digit (.const 16))) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let cursor := fun nextDigit => #[constantWord 83] ++ laneInputs 0 22 ++
    #[nextDigit,inputWord 23]
  let reference := fun view stamp => #[constantWord 78,view,outputWord 0,stamp,
    inputWord 24,inputWord 25] ++ laneInputs 26 4
  return {
    name := "trie_branch_pair_skip"
    circuit := ← lower (Array.replicate 30 64) expression
    receives := #[cursor (outputWord 0),reference (inputWord 20) (constantWord 0),
      reference (inputWord 21) (constantWord 0)]
    sends := #[cursor (outputWord 1),reference (inputWord 20) (constantWord 1),
      reference (inputWord 21) (constantWord 1)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Context0…19, old/new view20…21, digit22, remaining count23,
positive child count24, first/last suffix25…28/29…32,
old reference33…38 and new reference39…44. -/
def trieBranchPairChild (position : TrieSharedBranchPosition) : Except String NamedCircuit := do
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let total : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let digit : BVExpr 5 := .extract 0 5 (scalarInput 22)
  let nibble : BVExpr 4 := .extract 0 4 (scalarInput 22)
  let remaining : BVExpr 32 := .extract 0 32 (scalarInput 23)
  let childCount : BVExpr 32 := .extract 0 32 (scalarInput 24)
  let nextDepth : BVExpr 7 := .bin depth .add (.const 1)
  let nextDigit : BVExpr 5 := .bin digit .add (.const 1)
  let afterCount := rippleSubtract remaining childCount
  let nextPrefix : BVExpr 256 := .bin
    (.shiftLeft (trieCodecEvmWord 7) (.const (4 : BitVec 3))) .or
    (zeroExtend nibble 252)
  let parentSuffix := fun (start : Nat) => BVExpr.bin
    (.shiftRight (trieCodecEvmWord start) (.const (4 : BitVec 3))) .or
    (.shiftLeft (zeroExtend nibble 252) (.const (252 : BitVec 8)))
  let ordinary := [zeroExtend nextDepth 57] ++ wordLimbs nextPrefix ++
    wordLimbs (parentSuffix 25) ++ wordLimbs (parentSuffix 29) ++
    [zeroExtend digit 59,zeroExtend nextDigit 59,zeroExtend childCount 32,
     zeroExtend remaining 32,zeroExtend afterCount 32,zeroExtend total 32,
     zeroExtend depth 57]
  let firstGuard := if position.isFirst then
      zeroExtend (.bin remaining .xor total) 32
    else zeroExtend (.un .not (unsignedLess remaining total)) 63
  let lastGuard := if position.isLast then
      zeroExtend (.bin childCount .xor remaining) 32
    else zeroExtend (.un .not (unsignedLess childCount remaining)) 63
  let guards := [zeroExtend (.un .not (unsignedLess depth (.const 64))) 63,
    zeroExtend (.un .not (unsignedLess digit (.const 16))) 63,
    zeroExtend (.un .not (anyBit childCount)) 63,firstGuard,lastGuard]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let firstSuffix := if position.isFirst then laneOutputs 5 4 else laneInputs 12 4
  let lastSuffix := if position.isLast then laneOutputs 9 4 else laneInputs 16 4
  let context := trieWorkContext (outputWord 19) (laneInputs 7 4)
    (outputWord 18) firstSuffix lastSuffix
  let cursor := fun nextDigit count => #[constantWord 83] ++ context ++
    #[inputWord 20,inputWord 21,nextDigit,count]
  let childContext := trieWorkContext (outputWord 0) (laneOutputs 1 4)
    (outputWord 15) (laneInputs 25 4) (laneInputs 29 4)
  let oldCursor := trieWorkReferenceCursor (inputWord 33) (inputWord 34) (laneInputs 35 4)
  let newCursor := trieWorkReferenceCursor (inputWord 39) (inputWord 40) (laneInputs 41 4)
  let reference := fun view first stamp => #[constantWord 78,view,outputWord 13,stamp,
    inputWord first,inputWord (first+1)] ++ laneInputs (first+2) 4
  return {
    name := s!"trie_branch_pair_child_{position.suffix}"
    circuit := ← lower (Array.replicate 45 64) expression
    receives := #[cursor (outputWord 13) (outputWord 16),
      reference (inputWord 20) 33 (constantWord 0),
      reference (inputWord 21) 39 (constantWord 0)]
    sends := #[cursor (outputWord 14) (outputWord 17),
      reference (inputWord 20) 33 (constantWord 1),
      reference (inputWord 21) 39 (constantWord 1),
      trieWorkMessage childContext oldCursor newCursor]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Completion fixes digit16 and remaining count0 directly in the cursor.
Physical inputs are context20 and the old/new view IDs. -/
def trieBranchPairFinish : Except String NamedCircuit := do
  return {
    name := "trie_branch_pair_finish"
    circuit := ← lower (Array.replicate 22 64) (.const (0 : BitVec 0))
    receives := #[#[constantWord 83] ++ laneInputs 0 22 ++
      #[constantWord 16,constantWord 0]] }

def trieBranchPairWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← trieBranchPairBegin,← trieBranchPairSkip]
  for position in [TrieSharedBranchPosition.only,.first,.middle,.last] do
    workers := workers.push (← trieBranchPairChild position)
  return workers.push (← trieBranchPairFinish)

end ZkEvm.Circuit
