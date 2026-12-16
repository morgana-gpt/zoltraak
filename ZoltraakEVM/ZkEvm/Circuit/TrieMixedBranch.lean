import ZkEvm.Circuit.TrieBranchPair

/-! Mixed normalized branch/path splitting. Begin checks parent heads once;
the strictly increasing digit cursor carries them unchanged. At most one
branch is active, so one complete reference hint suffices. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def trieMixedBranchBit (first : Nat) : BVExpr 1 :=
  .un .not (anyBit (.bin (.extract 0 3 (scalarInput first)) .xor (.const 3)))

def trieMixedPathMatch (first : Nat) (digit : BVExpr 4) : BVExpr 1 :=
  .bin (.extract 2 1 (scalarInput first)) .and
    (.un .not (anyBit (.bin (.extract 60 4 (scalarInput (first+7))) .xor digit)))

def trieMixedPresent (first hint : Nat) (digit : BVExpr 4) : BVExpr 1 :=
  .bin (.bin (trieMixedBranchBit first) .and
    (anyBit (.extract 0 2 (scalarInput hint)))) .or (trieMixedPathMatch first digit)

def trieMixedMask {width : Nat} (value : BVExpr width) (active : BVExpr 1) : BVExpr width :=
  .bin value .and (.replicate width active (by omega))

/-- Context20,old/new cursor8. Requirements bind zero. Empty and branch
path fields are canonical through the actual Work81 message ports. -/
def trieMixedBranchBegin : Except String NamedCircuit := do
  let role : BVExpr 2 := .extract 0 2 (scalarInput 1)
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let count : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let remaining := rippleSubtract (.const 64) depth
  let head : BVExpr 4 := .extract 60 4 (scalarInput 15)
  let lastHead : BVExpr 4 := .extract 60 4 (scalarInput 19)
  let mut ordinary := [zeroExtend role 62,zeroExtend (.extract 0 32 (scalarInput 4)) 32,
    zeroExtend depth 57,zeroExtend count 32]
  let mut guards := [zeroExtend (unsignedLess (.const 2) role) 63,
    zeroExtend (.un .not (unsignedLess depth (.const 64))) 63,
    zeroExtend (.un .not (anyBit count)) 63,
    zeroExtend (.bin (trieMixedBranchBit 20) .and (trieMixedBranchBit 28)) 63]
  let mut required := BVExpr.bin (trieMixedBranchBit 20) .or (trieMixedBranchBit 28)
  required := .bin required .or (anyBit (.bin head .xor lastHead))
  for first in [20,28] do
    let kind : BVExpr 3 := .extract 0 3 (scalarInput first)
    let hp : BVExpr 1 := .extract 2 1 kind
    let invalid := BVExpr.bin (.bin hp .and (.extract 1 1 kind)) .or
      (.bin (.un .not hp) .and (.bin (.extract 0 1 kind) .xor (.extract 1 1 kind)))
    let length : BVExpr 7 := .extract 0 7 (scalarInput (first+2))
    ordinary := ordinary ++ [zeroExtend kind 61,
      trieMixedMask (scalarInput (first+1)) (anyBit kind),
      zeroExtend (trieMixedMask length hp) 57] ++
      wordLimbs (trieMixedMask (trieCodecEvmWord (first+4)) hp)
    guards := guards ++ [zeroExtend invalid 63,
      zeroExtend (.bin hp .and (.un .not (anyBit length))) 63,
      zeroExtend (.bin hp .and (unsignedLess remaining length)) 63]
    required := .bin required .or (.bin hp .and
      (anyBit (.bin head .xor (.extract 60 4 (scalarInput (first+7))))))
  guards := guards ++ [zeroExtend (.un .not required) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := #[inputWord 0,outputWord 0,inputWord 2,inputWord 3,outputWord 1,
    inputWord 5,outputWord 2] ++ laneInputs 7 4 ++ #[outputWord 3] ++ laneInputs 12 8
  let cursor := fun first => #[outputWord first,outputWord (first+1),outputWord (first+2),constantWord 0] ++ laneOutputs (first+3) 4
  let parents := cursor 4 ++ cursor 11
  return {
    name := "trie_mixed_branch_begin"
    circuit := ← lower (Array.replicate 36 64) expression
    receives := #[#[constantWord 81] ++ context ++ parents]
    sends := #[#[constantWord 84] ++ context ++ parents ++ #[constantWord 0,outputWord 3]]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieMixedReference (first : Nat) (digit stamp : PortWord) (values : Array PortWord) : Array PortWord :=
  #[constantWord 78,inputWord (first+1),digit,stamp] ++ values

/-- No reference hints or payload muxes: a branch cache must contain the
literal empty reference, and a virtual compact path must miss this digit. -/
def trieMixedBranchSkipEmpty : Except String NamedCircuit := do
  let digit : BVExpr 5 := .extract 0 5 (scalarInput 36)
  let nibble : BVExpr 4 := .extract 0 4 (scalarInput 36)
  let ordinary := [zeroExtend digit 59,zeroExtend (.bin digit .add (.const 1)) 59,
    zeroExtend (trieMixedBranchBit 20) 63,zeroExtend (trieMixedBranchBit 28) 63]
  let guards := [zeroExtend (.un .not (unsignedLess digit (.const 16))) 63,
    zeroExtend (trieMixedPathMatch 20 nibble) 63,zeroExtend (trieMixedPathMatch 28 nibble) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let cursor := fun j => #[constantWord 84] ++ laneInputs 0 36 ++ #[j,inputWord 37]
  let zeros := Array.replicate 6 (constantWord 0)
  return {
    name := "trie_mixed_branch_skip_empty"
    circuit := ← lower (Array.replicate 38 64) expression
    receives := #[cursor (outputWord 0),trieMixedReference 20 (outputWord 0) (constantWord 0) zeros,
      trieMixedReference 28 (outputWord 0) (constantWord 0) zeros]
    sends := #[cursor (outputWord 1),trieMixedReference 20 (outputWord 0) (outputWord 2) zeros,
      trieMixedReference 28 (outputWord 0) (outputWord 3) zeros]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Disjoint branch/HP masks gate every hint contribution. An exhausted
extension remains kind4/length0/path0 for the coalescing normalizer. -/
def trieMixedProjection (first hint : Nat) (digit : BVExpr 4) : List (BVExpr 64) := Id.run do
  let branch := trieMixedBranchBit first
  let matched := trieMixedPathMatch first digit
  let kind : BVExpr 3 := .extract 0 3 (scalarInput first)
  let referenceKind : BVExpr 2 := .extract 0 2 (scalarInput hint)
  let referenceSize : BVExpr 5 := .extract 0 5 (scalarInput (hint+1))
  let length : BVExpr 7 := .extract 0 7 (scalarInput (first+2))
  let nextKind := BVExpr.bin (trieMixedMask (zeroExtend referenceKind 1) branch) .xor
    (trieMixedMask kind matched)
  let nextLength := BVExpr.bin (trieMixedMask (zeroExtend referenceSize 2) branch) .xor
    (trieMixedMask (rippleSubtract length (.const 1)) matched)
  let nextPath := BVExpr.bin (trieMixedMask (trieCodecEvmWord (hint+2)) branch) .xor
    (trieMixedMask (.shiftLeft (trieCodecEvmWord (first+4)) (.const (4 : BitVec 3))) matched)
  let present := trieMixedPresent first hint digit
  return [zeroExtend nextKind 61,trieMixedMask (scalarInput (first+1)) matched,
    zeroExtend nextLength 57,.const 0] ++ wordLimbs nextPath ++
    [zeroExtend branch 63,zeroExtend present 63]

/-- Positive53: loop38,count38,first39…42,last43…46,reference47…52.
Zero44: loop38,reference38…43. Inactive complete cache pairs cancel0→0. -/
def trieMixedBranchChild (position : TrieSharedBranchPosition) (zeroChild : Bool := false) : Except String NamedCircuit := do
  let hint := if zeroChild then 38 else 47
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let total : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let digit : BVExpr 5 := .extract 0 5 (scalarInput 36)
  let nibble : BVExpr 4 := .extract 0 4 (scalarInput 36)
  let remaining : BVExpr 32 := .extract 0 32 (scalarInput 37)
  let childCount : BVExpr 32 := if zeroChild then .const 0 else .extract 0 32 (scalarInput 38)
  let suffix := fun first => BVExpr.bin (trieCodecEvmWord first) .and (.const (.ofNat 256 (2^256-16)))
  let firstChild : BVExpr 256 := if zeroChild then .const 0 else suffix 39
  let lastChild : BVExpr 256 := if zeroChild then .const 0 else suffix 43
  let parentSuffix := fun child => BVExpr.bin (.shiftRight child (.const (4 : BitVec 3))) .or
    (.shiftLeft (zeroExtend nibble 252) (.const (252 : BitVec 8)))
  let nextPrefix := BVExpr.bin (.shiftLeft (trieCodecEvmWord 7) (.const (4 : BitVec 3))) .or (zeroExtend nibble 252)
  let ordinary := [zeroExtend (.bin depth .add (.const 1)) 57] ++ wordLimbs nextPrefix ++
    wordLimbs (parentSuffix firstChild) ++ wordLimbs (parentSuffix lastChild) ++
    [zeroExtend digit 59,zeroExtend (.bin digit .add (.const 1)) 59,
     zeroExtend childCount 32,zeroExtend remaining 32,
     zeroExtend (rippleSubtract remaining childCount) 32,zeroExtend total 32,zeroExtend depth 57] ++
    wordLimbs firstChild ++ wordLimbs lastChild ++ trieMixedProjection 20 hint nibble ++
    trieMixedProjection 28 hint nibble ++ [zeroExtend (.extract 0 2 (scalarInput hint)) 62,
      zeroExtend (.extract 0 5 (scalarInput (hint+1))) 59]
  let guards := [zeroExtend (.un .not (unsignedLess digit (.const 16))) 63] ++
    (if zeroChild then [zeroExtend (.un .not (trieMixedPresent 20 hint nibble)) 63,
       zeroExtend (.un .not (trieMixedPresent 28 hint nibble)) 63]
     else [zeroExtend (.un .not (anyBit childCount)) 63,
       if position.isFirst then zeroExtend (.bin remaining .xor total) 32
       else zeroExtend (.un .not (unsignedLess remaining total)) 63,
       if position.isLast then zeroExtend (.bin childCount .xor remaining) 32
       else zeroExtend (.un .not (unsignedLess childCount remaining)) 63])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := trieWorkContext (outputWord 19) (laneInputs 7 4) (outputWord 18)
    (if !zeroChild && position.isFirst then laneOutputs 5 4 else laneInputs 12 4)
    (if !zeroChild && position.isLast then laneOutputs 9 4 else laneInputs 16 4)
  let cursor := fun j count => #[constantWord 84] ++ context ++ laneInputs 20 16 ++ #[j,count]
  let childContext := trieWorkContext (outputWord 0) (laneOutputs 1 4)
    (outputWord 15) (laneOutputs 20 4) (laneOutputs 24 4)
  let values := #[outputWord 48,outputWord 49] ++ laneInputs (hint+2) 4
  return {
    name := s!"trie_mixed_branch_child_{if zeroChild then "zero" else position.suffix}"
    circuit := ← lower (Array.replicate (if zeroChild then 44 else 53) 64) expression
    receives := #[cursor (outputWord 13) (outputWord 16),
      trieMixedReference 20 (outputWord 13) (constantWord 0) values,
      trieMixedReference 28 (outputWord 13) (constantWord 0) values]
    sends := #[cursor (outputWord 14) (outputWord 17),
      trieMixedReference 20 (outputWord 13) (outputWord 36) values,
      trieMixedReference 28 (outputWord 13) (outputWord 46) values,
      trieWorkMessage childContext (laneOutputs 28 8) (laneOutputs 38 8)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieMixedBranchFinish : Except String NamedCircuit := do
  return {
    name := "trie_mixed_branch_finish"
    circuit := ← lower (Array.replicate 36 64) (.const (0 : BitVec 0))
    receives := #[#[constantWord 84] ++ laneInputs 0 36 ++ #[constantWord 16,constantWord 0]] }

def trieMixedBranchWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← trieMixedBranchBegin,← trieMixedBranchSkipEmpty]
  for position in [TrieSharedBranchPosition.only,.first,.middle,.last] do
    workers := workers.push (← trieMixedBranchChild position)
  return workers.push (← trieMixedBranchChild .only true) |>.push (← trieMixedBranchFinish)

end ZkEvm.Circuit
