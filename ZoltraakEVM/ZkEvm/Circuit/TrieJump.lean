import ZkEvm.Circuit.TrieWork
import ZkEvm.Circuit.TrieGeometry

/-! Maximal fixed-count jumps consume one paired Work81 and emit one deeper
Work81. The receive reconstructs the selected last suffix and active HP
heads, so permutation matching enforces their identity without separate
wide equalities. Activity masks are shared by both ports. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def trieJumpInvalidKind (kind : BVExpr 3) : BVExpr 1 :=
  .bin (.extract 1 1 kind) .or
    (.bin (.extract 0 1 kind) .and (.un .not (.extract 2 1 kind)))

/-- The 36 physical inputs are the 20-word work context and old/new eight-word
cursors. Requirement slots 23/31 are reserved: actual ports bind zero.
All narrow public fields are computed canonical words, not raw private
carrier aliases. No clock, cache, helper call or extra witness is required. -/
def trieJump (count : Nat) : Except String NamedCircuit := do
  if count = 0 || count > 64 then throw "trie jump count must be in 1…64"
  let role : BVExpr 2 := .extract 0 2 (scalarInput 1)
  let ownerTop : BVExpr 32 := .extract 0 32 (scalarInput 4)
  let depth : BVExpr 7 := .extract 0 7 (scalarInput 6)
  let keyCount : BVExpr 32 := .extract 0 32 (scalarInput 11)
  let oldKind : BVExpr 3 := .extract 0 3 (scalarInput 20)
  let newKind : BVExpr 3 := .extract 0 3 (scalarInput 28)
  let oldActive : BVExpr 1 := .extract 2 1 oldKind
  let newActive : BVExpr 1 := .extract 2 1 newKind
  let oldLength : BVExpr 7 := .extract 0 7 (scalarInput 22)
  let newLength : BVExpr 7 := .extract 0 7 (scalarInput 30)
  let firstSuffix := trieCodecEvmWord 12
  let consumedBits := 4*count
  let headMask : BVExpr 256 := .const (.ofNat 256 (2^256-2^(256-consumedBits)))
  let sharedHead := BVExpr.bin firstSuffix .and headMask
  let lastSuffix := BVExpr.bin sharedHead .or
    (.bin (trieCodecEvmWord 16) .and (.un .not headMask))
  let oldPath := BVExpr.bin sharedHead .or
    (.bin (trieCodecEvmWord 24) .and (.un .not headMask))
  let newPath := BVExpr.bin sharedHead .or
    (.bin (trieCodecEvmWord 32) .and (.un .not headMask))
  let geometry ← trieJumpGeometry count (trieCodecEvmWord 7) depth
    oldPath oldLength oldActive newPath newLength newActive firstSuffix lastSuffix
  -- One mask per side serves the receive and its statically shifted send.
  -- Its head binds the actual Work81 path; discarded private head bits do
  -- not get a second local equality check or influence any public field.
  let oldCanonicalPath := BVExpr.bin oldPath .and (.replicate 256 oldActive rfl)
  let newCanonicalPath := BVExpr.bin newPath .and (.replicate 256 newActive rfl)
  let shift : BVExpr 9 := .const (.ofNat 9 consumedBits)
  let oldTail := BVExpr.shiftLeft oldCanonicalPath shift
  let newTail := BVExpr.shiftLeft newCanonicalPath shift
  let oldHandle := BVExpr.bin (scalarInput 21) .and (.replicate 64 oldActive rfl)
  let newHandle := BVExpr.bin (scalarInput 29) .and (.replicate 64 newActive rfl)
  let oldCanonicalLength := BVExpr.bin oldLength .and (.replicate 7 oldActive rfl)
  let newCanonicalLength := BVExpr.bin newLength .and (.replicate 7 newActive rfl)
  let ordinary := [zeroExtend role 62,zeroExtend ownerTop 32,zeroExtend depth 57,
    zeroExtend keyCount 32,zeroExtend oldKind 61,oldHandle,zeroExtend oldCanonicalLength 57,
    zeroExtend newKind 61,newHandle,zeroExtend newCanonicalLength 57,
    zeroExtend geometry.nextDepth 57] ++
    wordLimbs geometry.nextPrefix ++ wordLimbs geometry.nextFirstSuffix ++
    wordLimbs geometry.nextLastSuffix ++ wordLimbs oldCanonicalPath ++
    wordLimbs newCanonicalPath ++ wordLimbs oldTail ++ wordLimbs newTail ++
    [zeroExtend geometry.oldRemainingLength 57,zeroExtend geometry.newRemainingLength 57] ++
    wordLimbs lastSuffix
  let guards := geometry.zeroGuards ++ [
    zeroExtend (unsignedLess (.const 2) role) 63,
    zeroExtend (.un .not (anyBit keyCount)) 63,
    zeroExtend (trieJumpInvalidKind oldKind) 63,
    zeroExtend (trieJumpInvalidKind newKind) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let context := fun currentDepth prefixWords firstWords lastWords =>
    #[inputWord 0,outputWord 0,inputWord 2,inputWord 3,outputWord 1,inputWord 5,currentDepth] ++
    prefixWords ++ #[outputWord 3] ++ firstWords ++ lastWords
  let incomingContext := context (outputWord 2) (laneInputs 7 4) (laneInputs 12 4) (laneOutputs 41 4)
  let outgoingContext := context (outputWord 10) (laneOutputs 11 4) (laneOutputs 15 4) (laneOutputs 19 4)
  let incomingOld := #[outputWord 4,outputWord 5,outputWord 6,constantWord 0] ++ laneOutputs 23 4
  let incomingNew := #[outputWord 7,outputWord 8,outputWord 9,constantWord 0] ++ laneOutputs 27 4
  let outgoingOld := #[outputWord 4,outputWord 5,outputWord 39,constantWord 0] ++ laneOutputs 31 4
  let outgoingNew := #[outputWord 7,outputWord 8,outputWord 40,constantWord 0] ++ laneOutputs 35 4
  return {
    name := s!"trie_jump_{count}"
    circuit := ← lower (Array.replicate 36 64) expression
    receives := #[trieWorkMessage incomingContext incomingOld incomingNew]
    sends := #[trieWorkMessage outgoingContext outgoingOld outgoingNew]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieJumpWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for count in List.range 64 do workers := workers.push (← trieJump (count+1))
  return workers

end ZkEvm.Circuit
