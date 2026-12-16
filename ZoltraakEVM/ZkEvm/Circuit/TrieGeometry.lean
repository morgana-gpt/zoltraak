import ZkEvm.Circuit.TrieCodec

/-! Fixed-count sparse-traversal geometry expressions. A traversal prefix is
right-aligned; selected-key suffixes and compact paths are left-aligned.
The parent inlines these expressions in its own resource jump bodies. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

structure TrieJumpGeometry where
  nextPrefix : BVExpr 256
  nextDepth : BVExpr 7
  oldRemainingPath : BVExpr 256
  oldRemainingLength : BVExpr 7
  newRemainingPath : BVExpr 256
  newRemainingLength : BVExpr 7
  nextFirstSuffix : BVExpr 256
  nextLastSuffix : BVExpr 256
  zeroGuards : List (BVExpr 64)

/-- Build one fixed jump count, 1…64. The caller supplies already typed
depths, lengths and activity bits and constrains every returned zero guard.
Prefix canonicality and selected-key interval provenance remain caller
invariants; all word expressions themselves are modulo 2^256. -/
def trieJumpGeometry
    (count : Nat) («prefix» : BVExpr 256) (depth : BVExpr 7)
    (oldPath : BVExpr 256) (oldLength : BVExpr 7) (oldActive : BVExpr 1)
    (newPath : BVExpr 256) (newLength : BVExpr 7) (newActive : BVExpr 1)
    (firstSuffix lastSuffix : BVExpr 256) : Except String TrieJumpGeometry := do
  if count = 0 || count > 64 then throw "trie jump count must be in 1…64"
  let count7 : BVExpr 7 := .const (.ofNat 7 count)
  let consumedBits := 4*count
  -- Nine bits retain the constant 256 for the full-word case.
  let shift : BVExpr 9 := .const (.ofNat 9 consumedBits)
  let nextDepthWide : BVExpr 8 := .bin (zeroExtend depth 1) .add (.const (.ofNat 8 count))
  let remainingDepth : BVExpr 7 := rippleSubtract (.const 64) depth
  let firstSegment := BVExpr.extract (256-consumedBits) consumedBits firstSuffix
  let lastSegment := BVExpr.extract (256-consumedBits) consumedBits lastSuffix
  let oldSegment := BVExpr.extract (256-consumedBits) consumedBits oldPath
  let newSegment := BVExpr.extract (256-consumedBits) consumedBits newPath
  -- Ungated equality can use affine bit equalities directly. Active path
  -- equalities use one gated mismatch bit, avoiding a gate per compared bit.
  let suffixMismatch := BVExpr.bin firstSegment .xor lastSegment
  let commonGuards := (List.range ((consumedBits+63)/64)).map fun word =>
    BVExpr.extract (64*word) 64 suffixMismatch
  let oldMismatch := anyBit (.bin firstSegment .xor oldSegment)
  let newMismatch := anyBit (.bin firstSegment .xor newSegment)
  let pathGuards := [
    zeroExtend (.bin oldActive .and (unsignedLess oldLength count7)) 63,
    zeroExtend (.bin oldActive .and (unsignedLess remainingDepth oldLength)) 63,
    zeroExtend (.bin newActive .and (unsignedLess newLength count7)) 63,
    zeroExtend (.bin newActive .and (unsignedLess remainingDepth newLength)) 63,
    zeroExtend (.bin oldActive .and oldMismatch) 63,
    zeroExtend (.bin newActive .and newMismatch) 63]
  let maximalityGuards := if count < 64 then
    let nextFirst := BVExpr.extract (252-consumedBits) 4 firstSuffix
    let nextLast := BVExpr.extract (252-consumedBits) 4 lastSuffix
    let nextOld := BVExpr.extract (252-consumedBits) 4 oldPath
    let nextNew := BVExpr.extract (252-consumedBits) 4 newPath
    let suffixDisagreement := anyBit (.bin nextFirst .xor nextLast)
    let oldDisagreement := BVExpr.bin oldActive .and (anyBit (.bin nextFirst .xor nextOld))
    let newDisagreement := BVExpr.bin newActive .and (anyBit (.bin nextFirst .xor nextNew))
    let allAgree := BVExpr.un .not
      (.bin (.bin suffixDisagreement .or oldDisagreement) .or newDisagreement)
    let oldCanContinue := BVExpr.bin (.un .not oldActive) .or (unsignedLess count7 oldLength)
    let newCanContinue := BVExpr.bin (.un .not newActive) .or (unsignedLess count7 newLength)
    let canContinue := BVExpr.bin (unsignedLess nextDepthWide (.const 64)) .and
      (.bin oldCanContinue .and newCanContinue)
    [zeroExtend (.bin canContinue .and allAgree) 63]
    else []
  let zeroGuards := [zeroExtend (unsignedLess (.const 64) depth) 63,
    zeroExtend (unsignedLess (.const 64) nextDepthWide) 63] ++
    commonGuards ++ pathGuards ++ maximalityGuards
  return {
    nextPrefix := .bin (.shiftLeft «prefix» shift) .or
      (.shiftRight firstSuffix (.const (.ofNat 9 (256-consumedBits))))
    nextDepth := .extract 0 7 nextDepthWide
    oldRemainingPath := .bin (.shiftLeft oldPath shift) .and (.replicate 256 oldActive rfl)
    oldRemainingLength := .bin (rippleSubtract oldLength count7) .and (.replicate 7 oldActive rfl)
    newRemainingPath := .bin (.shiftLeft newPath shift) .and (.replicate 256 newActive rfl)
    newRemainingLength := .bin (rippleSubtract newLength count7) .and (.replicate 7 newActive rfl)
    nextFirstSuffix := .shiftLeft firstSuffix shift
    nextLastSuffix := .shiftLeft lastSuffix shift
    zeroGuards }

end ZkEvm.Circuit
