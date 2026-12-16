import ZkEvm.Circuit.TrieWork

/-! Sparse branch splitting when both sides use the same authenticated view.
Only selected child digits are read. The other fields are identical because
the views coincide, and their reference histories remain at timestamp zero. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Inputs are the twenty-word work context followed by one shared view ID.
The receive tuple binds both branch cursors to this same view. -/
def trieSharedBranchBegin : Except String NamedCircuit := do
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let count : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let ordinary := [zeroExtend depth 57,zeroExtend count 32]
  let guards := [zeroExtend (.un .not (unsignedLess depth (.const 64))) 63,
    zeroExtend (.un .not (anyBit count)) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := trieWorkContext (outputWord 0) (laneInputs 7 4)
    (outputWord 1) (laneInputs 12 4) (laneInputs 16 4)
  let cursor := trieWorkBranchCursor (inputWord 20)
  return {
    name := "trie_shared_branch_begin"
    circuit := ← lower (Array.replicate 21 64) expression
    receives := #[trieWorkMessage context cursor cursor]
    sends := #[#[constantWord 82] ++ context ++
      #[inputWord 20,constantWord 0,outputWord 1]]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- These four cases record whether the current positive child count is the
first and/or last positive count. Boundary suffix equalities are expressed
by the actual incoming/outgoing ports, rather than a gated 256-bit equality. -/
inductive TrieSharedBranchPosition where
  | only | first | middle | last

def TrieSharedBranchPosition.isFirst : TrieSharedBranchPosition → Bool
  | .only | .first => true
  | .middle | .last => false

def TrieSharedBranchPosition.isLast : TrieSharedBranchPosition → Bool
  | .only | .last => true
  | .first | .middle => false

def TrieSharedBranchPosition.suffix : TrieSharedBranchPosition → String
  | .only => "only"
  | .first => "first"
  | .middle => "middle"
  | .last => "last"

/-- Inputs0…19: work context;20: shared view;21: next digit lower bound;
22: remaining count;23: selected digit;24: positive child count;
25…28/29…32: first/last child suffix;33: reference kind;34: inline size;
35…38: reference payload. The authenticated reference history supplies its
canonical kind, size and padding. Digits use four bits and counts32. -/
def trieSharedBranchChild (position : TrieSharedBranchPosition) : Except String NamedCircuit := do
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let total : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let lowerDigit : BVExpr 5 := .extract 0 5 (scalarInput 21)
  let remaining : BVExpr 32 := .extract 0 32 (scalarInput 22)
  let digit : BVExpr 4 := .extract 0 4 (scalarInput 23)
  let childCount : BVExpr 32 := .extract 0 32 (scalarInput 24)
  let nextDepth : BVExpr 7 := .bin depth .add (.const 1)
  let nextDigit : BVExpr 5 := .bin (zeroExtend digit 1) .add (.const 1)
  let afterCount := rippleSubtract remaining childCount
  let nextPrefix : BVExpr 256 := .bin
    (.shiftLeft (trieCodecEvmWord 7) (.const (4 : BitVec 3))) .or
    (zeroExtend digit 252)
  let parentSuffix := fun (start : Nat) => BVExpr.bin
    (.shiftRight (trieCodecEvmWord start) (.const (4 : BitVec 3))) .or
    (.shiftLeft (zeroExtend digit 252) (.const (252 : BitVec 8)))
  let ordinary := [zeroExtend nextDepth 57] ++ wordLimbs nextPrefix ++
    wordLimbs (parentSuffix 25) ++ wordLimbs (parentSuffix 29) ++
    [zeroExtend digit 60,zeroExtend nextDigit 59,zeroExtend childCount 32,
     zeroExtend remaining 32,zeroExtend afterCount 32,zeroExtend total 32,
     zeroExtend depth 57,zeroExtend lowerDigit 59]
  let firstGuard := if position.isFirst then
      zeroExtend (.bin remaining .xor total) 32
    else zeroExtend (.un .not (unsignedLess remaining total)) 63
  let lastGuard := if position.isLast then
      zeroExtend (.bin childCount .xor remaining) 32
    else zeroExtend (.un .not (unsignedLess childCount remaining)) 63
  let guards := [zeroExtend (.un .not (unsignedLess depth (.const 64))) 63,
    zeroExtend (unsignedLess (zeroExtend digit 1) lowerDigit) 63,
    zeroExtend (.un .not (anyBit childCount)) 63,firstGuard,lastGuard]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let firstSuffix := if position.isFirst then laneOutputs 5 4 else laneInputs 12 4
  let lastSuffix := if position.isLast then laneOutputs 9 4 else laneInputs 16 4
  let context := trieWorkContext (outputWord 19) (laneInputs 7 4)
    (outputWord 18) firstSuffix lastSuffix
  let childContext := trieWorkContext (outputWord 0) (laneOutputs 1 4)
    (outputWord 15) (laneInputs 25 4) (laneInputs 29 4)
  let childCursor := trieWorkReferenceCursor (inputWord 33) (inputWord 34) (laneInputs 35 4)
  let reference := fun stamp => #[constantWord 78,inputWord 20,outputWord 13,stamp,
    inputWord 33,inputWord 34] ++ laneInputs 35 4
  return {
    name := s!"trie_shared_branch_child_{position.suffix}"
    circuit := ← lower (Array.replicate 39 64) expression
    receives := #[#[constantWord 82] ++ context ++
      #[inputWord 20,outputWord 20,outputWord 16],reference (constantWord 0)]
    sends := #[#[constantWord 82] ++ context ++
      #[inputWord 20,outputWord 14,outputWord 17],reference (constantWord 1),
      trieWorkMessage childContext childCursor childCursor]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- The cursor itself certifies zero remaining count. No child references
are scanned and no Boolean rows are needed at completion. -/
def trieSharedBranchFinish : Except String NamedCircuit := do
  return {
    name := "trie_shared_branch_finish"
    circuit := ← lower (Array.replicate 22 64) (.const (0 : BitVec 0))
    receives := #[#[constantWord 82] ++ laneInputs 0 22 ++ #[constantWord 0]] }

def trieSharedBranchWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← trieSharedBranchBegin]
  for position in [TrieSharedBranchPosition.only,.first,.middle,.last] do
    workers := workers.push (← trieSharedBranchChild position)
  return workers.push (← trieSharedBranchFinish)

end ZkEvm.Circuit
