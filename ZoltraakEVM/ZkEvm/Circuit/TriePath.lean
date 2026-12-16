import ZkEvm.Circuit.TrieAccount
import ZkEvm.Circuit.TrieNodeHeader

/-! Parse two-field trie nodes. Compact paths and references use the shared
pure codecs; their result advice is bound by actual pure-call receipts.
Leaf values remain bounded byte views for the account/storage leaf client. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def triePathWords (first count : Nat) : BVExpr 512 :=
  (List.range count).foldl (fun result limb => .bin result .xor
    (.un (.rotateLeft (64*limb)) (zeroExtend (scalarInput (first+limb)) 448))) (.const 0)

def triePathWindow (source : BVExpr 512) (byteOffset : Nat) : Array (BVExpr 64) :=
  let window : BVExpr 264 := .extract (8*byteOffset) 264 source
  (Array.range 5).map fun limb => .extract (64*limb) 64 window

def triePathZeroGuards (ordinary guards : Nat) : Array Nat :=
  (Array.range (64*guards)).map (· + 64*ordinary)

def triePathEqual {width : Nat} (left right : BVExpr width) : BVExpr 1 :=
  .un .not (anyBit (.bin left .xor right))

def triePathGated (condition : BVExpr 1) (guard : BVExpr 64) : BVExpr 64 :=
  .bin guard .and (.replicate 64 condition rfl)

/-- Header inputs: run,ticket,viewId,encodedSize,clock,claim4. Buffer
forms add word0/word1, their old timestamps, then six HP result words.
Literal forms add only the six HP result words. -/
def triePathCompact (literal shortData : Bool) (outerHeader : Nat) : Except String NamedCircuit := do
  let resultStart := if literal then 9 else 19
  let source := triePathWords (if literal then 5 else 9) (if literal then 4 else 8)
  let rlpPrefix : BVExpr 8 := .extract (8*outerHeader) 8 source
  let byteCount : BVExpr 10 := if shortData then zeroExtend (.extract 0 6 rlpPrefix) 4 else .const 1
  let itemHeader := if shortData then 1 else 0
  let nextPosition : BVExpr 10 := .bin byteCount .add (.const (.ofNat 10 (outerHeader+itemHeader)))
  let secondActive := unsignedLess (.const (32 : BitVec 10)) nextPosition
  let ordinary := [add64 (scalarInput 4) (.const 1),zeroExtend nextPosition 54,
    zeroExtend (rippleSubtract (smallVar 3) (.const (.ofNat 10 outerHeader))) 54,
    zeroExtend secondActive 63,zeroExtend byteCount 54] ++
    (triePathWindow source (outerHeader+itemHeader)).toList
  let mut guards := [carry (scalarInput 4),
    smallBorrow (smallVar 3) (.bin nextPosition .add (.const 1))]
  if shortData then guards := guards ++ [
    zeroExtend (unsignedLess rlpPrefix (.const 0x82)) 63,
    zeroExtend (unsignedLess (.const 0xa1) rlpPrefix) 63]
  -- A single-byte HP payload is itself below0x40, as checked by the codec.
  if !literal then guards := guards ++ [timestampGuard (scalarInput 17) (scalarInput 4),
    triePathGated secondActive (timestampGuard (scalarInput 18) (scalarInput 4))]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let ready := #[constantWord 73,inputWord 0,inputWord 1,inputWord 2,constantWord 0,
    inputWord 3,inputWord 4,constantWord outerHeader,outputWord 2,constantWord 1,
    constantWord (if literal then 1 else 0)] ++ laneInputs 5 4
  let cursor := #[constantWord 77,inputWord 0,inputWord 1,inputWord 2,inputWord 3,
    outputWord 0,outputWord 1,constantWord (if literal then 1 else 0)] ++
    laneInputs resultStart 6 ++ laneInputs 5 4
  let mut receives := #[ready]
  let mut sends := #[cursor]
  if !literal then
    receives := receives ++ #[memory 20 (inputWord 2) (constantWord 0) (inputWord 17) (laneInputs 9 4),
      memory 20 (inputWord 2) (constantWord 1) (inputWord 18) (laneInputs 13 4)]
    sends := sends ++ #[memory 20 (inputWord 2) (constantWord 0) (inputWord 4) (laneInputs 9 4),
      memory 20 (inputWord 2) (constantWord 1)
        (.select 3 (inputWord 4) (inputWord 18)) (laneInputs 13 4)]
  return {
    name := s!"trie_path_compact_{if literal then "inline" else s!"buffer_{outerHeader}"}_{if shortData then "short" else "single"}"
    circuit := ← lower (Array.replicate (if literal then 15 else 25) 64) expression
    zeroOutputs := triePathZeroGuards ordinary.length guards.length
    receives
    sends
    calls := #[⟨"trie_compact_path_decode",#[outputWord 4] ++ laneOutputs 5 5,
      laneInputs resultStart 6⟩] }

/-- Remaining path-node inputs: run,ticket,viewId,size,clock,position,
path4,nibbleCount,claim4. The receive fixes the leaf flag and source kind. -/
def triePathReceive (literal leaf : Bool) : Array PortWord :=
  #[constantWord 77,inputWord 0,inputWord 1,inputWord 2,inputWord 3,inputWord 4,
    inputWord 5,constantWord (if literal then 1 else 0)] ++ laneInputs 6 4 ++
    #[inputWord 10,constantWord (if leaf then 1 else 0)] ++ laneInputs 11 4

def triePathSummary (literal : Bool) (kind : Nat) (clock valueOffset valueLength : PortWord) : Array PortWord :=
  #[constantWord 76,inputWord 0,inputWord 1,inputWord 2,inputWord 3,clock,
    constantWord (if literal then 1 else 0),constantWord kind,inputWord 10] ++
    laneInputs 6 4 ++ #[valueOffset,valueLength] ++ laneInputs 11 4

/-- Extension result advice contains consumed bytes,kind,inline size,payload4.
Flag78 caches the whole reference in one readonly timestamp history. -/
def triePathExtension (literal : Bool) (alignment : Fin 32) : Except String NamedCircuit := do
  let resultStart := if literal then 15 else 25
  let closeStamp := resultStart+7
  let source := triePathWords (if literal then 11 else 15) (if literal then 4 else 8)
  let position : BVExpr 10 := smallVar 5
  let shift := BVExpr.append (.extract 0 5 position) (.const (0 : BitVec 3)) rfl
  let windowSource := if literal then BVExpr.shiftRight source shift else source
  let window := triePathWindow windowSource (if literal then 0 else alignment.val)
  let consumed : BVExpr 10 := smallVar resultStart
  let kind : BVExpr 2 := .extract 0 2 (scalarInput (resultStart+1))
  let secondActive := unsignedLess (.const (32 : BitVec 10))
    (.bin (.const (.ofNat 10 alignment.val)) .add consumed)
  let index : BVExpr 10 := .shiftRight position (.const (5 : BitVec 8))
  let remaining := rippleSubtract (smallVar 3) position
  let ordinary := [add64 (scalarInput 4) (.const 1),zeroExtend index 54,
    zeroExtend (.bin index .add (.const 1)) 54,zeroExtend secondActive 63,
    zeroExtend remaining 54] ++ window.toList
  let mut guards := [carry (scalarInput 4),smallBorrow (smallVar 3) position,
    zeroExtend (.bin consumed .xor remaining) 54,
    zeroExtend (.un .not (anyBit kind)) 63,
    zeroExtend (unsignedLess (.extract 0 7 (scalarInput 10)) (.const 1)) 63,
    zeroExtend (unsignedLess (.const 63) (.extract 0 7 (scalarInput 10))) 63]
  if !literal then guards := guards ++ [
    zeroExtend (.bin (.extract 0 5 position) .xor (.const (.ofNat 5 alignment.val))) 59,
    timestampGuard (scalarInput 23) (scalarInput 4),
    triePathGated secondActive (timestampGuard (scalarInput 24) (scalarInput 4))]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let payload := laneInputs (resultStart+3) 4
  let referenceHistory := fun stamp =>
    #[constantWord 78,inputWord 2,constantWord 0,stamp,inputWord (resultStart+1),
      inputWord (resultStart+2)] ++ payload
  let mut receives := #[triePathReceive literal false,
    referenceHistory (inputWord closeStamp)]
  let mut sends := #[triePathSummary literal 2 (outputWord 0) (constantWord 0) (constantWord 0),
    referenceHistory (constantWord 0)]
  if !literal then
    receives := receives ++ #[memory 20 (inputWord 2) (outputWord 1) (inputWord 23) (laneInputs 15 4),
      memory 20 (inputWord 2) (outputWord 2) (inputWord 24) (laneInputs 19 4)]
    sends := sends ++ #[memory 20 (inputWord 2) (outputWord 1) (inputWord 4) (laneInputs 15 4),
      memory 20 (inputWord 2) (outputWord 2)
        (.select 3 (inputWord 4) (inputWord 24)) (laneInputs 19 4)]
  return {
    name := s!"trie_extension_{if literal then "inline" else s!"buffer_{alignment.val}"}"
    circuit := ← lower (Array.replicate (closeStamp+1) 64) expression
    zeroOutputs := triePathZeroGuards ordinary.length guards.length
    receives
    sends
    calls := #[⟨"trie_child_reference_decode",#[outputWord 4] ++ laneOutputs 5 5,
      laneInputs resultStart 7⟩] }

inductive TrieLeafValueKind where
  | single | shortData | longData
  deriving DecidableEq

def TrieLeafValueKind.name : TrieLeafValueKind → String
  | .single => "single" | .shortData => "short" | .longData => "long"

/-- Certify the second field's canonical outer string and exact node extent.
The account/storage client subsequently decodes and authenticates its payload. -/
def triePathLeaf (literal : Bool) (valueKind : TrieLeafValueKind) : Except String NamedCircuit := do
  let source := triePathWords (if literal then 11 else 15) (if literal then 4 else 8)
  let position : BVExpr 10 := smallVar 5
  let alignment : BVExpr 5 := .extract 0 5 position
  let shift := BVExpr.append alignment (.const (0 : BitVec 3)) rfl
  let selected : BVExpr 16 := .extract 0 16 (.shiftRight source shift)
  let rlpPrefix : BVExpr 10 := zeroExtend (.extract 0 8 selected) 2
  let following : BVExpr 10 := zeroExtend (.extract 8 8 selected) 2
  let (payloadSize,headerSize,specific) := match valueKind with
    | .single => (small 1,0,[smallBorrow (small 127) rlpPrefix])
    | .shortData =>
      let count := rippleSubtract rlpPrefix (small 128)
      (count,1,[smallBorrow rlpPrefix (small 129),smallBorrow (small 183) rlpPrefix,
        triePathGated (triePathEqual count (small 1)) (smallBorrow following (small 128))])
    | .longData => (following,2,[zeroExtend (.bin rlpPrefix .xor (small 184)) 54,
        smallBorrow following (small 56),smallBorrow (small 110) following])
  let payloadOffset := BVExpr.bin position .add (small headerSize)
  let endPosition := BVExpr.bin payloadOffset .add payloadSize
  let secondActive : BVExpr 1 := if valueKind == .single then .const 0
    else triePathEqual alignment (.const 31)
  let index : BVExpr 10 := .shiftRight position (.const (5 : BitVec 8))
  let ordinary := [add64 (scalarInput 4) (.const 1),zeroExtend index 54,
    zeroExtend (.bin index .add (.const 1)) 54,zeroExtend secondActive 63,
    zeroExtend payloadSize 54,zeroExtend payloadOffset 54]
  let mut guards := specific ++ [carry (scalarInput 4),
    zeroExtend (.bin endPosition .xor (smallVar 3)) 54]
  if !literal then guards := guards ++ [timestampGuard (scalarInput 23) (scalarInput 4),
    triePathGated secondActive (timestampGuard (scalarInput 24) (scalarInput 4))]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let viewRecord := fun stamp => #[constantWord 85,inputWord 2,stamp,inputWord 0,
    inputWord 1,inputWord 3,outputWord 0,constantWord (if literal then 1 else 0),
    inputWord 10] ++ laneInputs 6 4 ++ #[outputWord 5,outputWord 4] ++ laneInputs 11 4
  let mut receives := #[triePathReceive literal true,
    viewRecord (inputWord (if literal then 15 else 25))]
  let mut sends := #[triePathSummary literal 3 (outputWord 0) (outputWord 5) (outputWord 4),
    viewRecord (constantWord 0)]
  if !literal then
    receives := receives ++ #[memory 20 (inputWord 2) (outputWord 1) (inputWord 23) (laneInputs 15 4),
      memory 20 (inputWord 2) (outputWord 2) (inputWord 24) (laneInputs 19 4)]
    sends := sends ++ #[memory 20 (inputWord 2) (outputWord 1) (inputWord 4) (laneInputs 15 4),
      memory 20 (inputWord 2) (outputWord 2)
        (.select 3 (inputWord 4) (inputWord 24)) (laneInputs 19 4)]
  return {
    name := s!"trie_leaf_value_{if literal then "inline" else "buffer"}_{valueKind.name}"
    circuit := ← lower (Array.replicate (if literal then 16 else 26) 64) expression
    zeroOutputs := triePathZeroGuards ordinary.length guards.length
    receives
    sends }

def trieNodeEmpty : Except String NamedCircuit := do
  let ⟨_,expression⟩ := packWords []
  return {
    name := "trie_node_empty"
    circuit := ← lower (Array.replicate 8 64) expression
    receives := #[#[constantWord 73,inputWord 0,inputWord 1,inputWord 2,constantWord 0,
      constantWord 1,inputWord 3,constantWord 1,constantWord 0,constantWord 0,
      constantWord 0] ++ laneInputs 4 4]
    sends := #[#[constantWord 76,inputWord 0,inputWord 1,inputWord 2,constantWord 1,
      inputWord 3,constantWord 0,constantWord 0,constantWord 0] ++
      Array.replicate 6 (constantWord 0) ++ laneInputs 4 4] }

def triePathWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[← trieNodeEmpty]
  for header in [1,2] do
    for shortData in [false,true] do result := result.push (← triePathCompact false shortData header)
  for shortData in [false,true] do result := result.push (← triePathCompact true shortData 1)
  for alignment in List.finRange 32 do result := result.push (← triePathExtension false alignment)
  result := result.push (← triePathExtension true 0)
  for literal in [false,true] do
    for kind in [TrieLeafValueKind.single,.shortData,.longData] do
      -- A literal node has at most31 bytes, so a56-byte value cannot occur.
      if !literal || kind != .longData then result := result.push (← triePathLeaf literal kind)
  return result

end ZkEvm.Circuit
