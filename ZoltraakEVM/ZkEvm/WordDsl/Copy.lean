import ZkEvm.WordDsl.BytePrefix

/-! Pure partial-word copy helpers, without resource reads or timestamps.

copy_tail has the legacy 15-word argument ABI and copies exactly count bytes.
copy_fragment adds valid_count and zero-fills the rest of the target interval.
Both retain bytes outside that interval. Public source/target limb windows
give 4*4 conformations; dynamic byte counts share masks instead of creating
another alignment axis. Callers own every RAM/ROM/stack interaction.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Copy
open StackStep

/-- The caller's right-shift fragment already checked the public limb rank
and the low byte coordinate. This mask reuses that exact checked coordinate. -/
private def startPrefix (registerPrefix : String) (rank : Fin 4) (lowByte : Expr) : WordWindow.Fragment := Id.run do
  let lowMask := word s!"{registerPrefix}_mask"
  let partialMask := lowMask.xor (literal (2 ^ 64 - 1))
  let resultAt := fun position =>
    let byteRank := 3 - position
    if byteRank < rank.val then literal (2 ^ 64 - 1)
    else if byteRank = rank.val then partialMask else literal 0
  return {
    instructions := #[instruction s!"{registerPrefix}_mask" "Partial mask at the checked target byte coordinate"
      (.mask64 (lowByte.scale 8) .leftRetained)]
    assertions := #[]
    result := ⟨resultAt 0, resultAt 1, resultAt 2, resultAt 3⟩ }

/-- Zero a checked target interval without constructing a source window,
shifted data, or any source-side mask. -/
def zeroFragment (registerPrefix : String) (old : Word256) (targetOffset count : Expr)
    (targetWords : Fin 4) : WordWindow.Fragment := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let start := startPrefix s!"{registerPrefix}_start" targetWords (localWord "byte_in_limb")
  let finish := BytePrefix.boundedFragment s!"{registerPrefix}_end_mask" (localWord "end")
  let masks := (finish.result.zipWith start.result Expr.xor).toArray
  let mut instructions := #[
    instruction s!"{registerPrefix}_end" "Exact end of the zeroed target interval"
      (.add64 targetOffset count (some false)),
    instruction s!"{registerPrefix}_limit" "Zeroed interval ends no later than byte 32"
      (.sub64 (literal 32) (localWord "end") (some false)),
    instruction s!"{registerPrefix}_byte_in_limb" "Checked residual target byte position"
      (.slice targetOffset 0 3)] ++ start.instructions ++ finish.instructions
  for limb in [:4] do
    instructions := instructions.push (instruction s!"{registerPrefix}_keep_{limb}" "Keep only bytes outside the target interval"
      (.and64 (old.toArray[limb]?.getD (literal 0))
        ((masks[limb]?.getD (literal 0)).xor (literal (2 ^ 64 - 1)))))
  return {
    instructions
    assertions := finish.assertions ++ #[.equal targetOffset ((literal (8 * targetWords.val)).xor (localWord "byte_in_limb"))]
    result := ⟨localWord "keep_0", localWord "keep_1", localWord "keep_2", localWord "keep_3"⟩ }

def fragment (registerPrefix : String) (old first second : Word256)
    (sourceOffset targetOffset count : Expr) (validCount : Option Expr)
    (sourceWords targetWords : Fin 4) : WordWindow.Fragment := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let source := WordWindow.fragment s!"{registerPrefix}_source" first second sourceOffset sourceWords
  let positioned := WordWindow.shiftRight s!"{registerPrefix}_position" source.result targetOffset targetWords
  let start := startPrefix s!"{registerPrefix}_start" targetWords
    (WordWindow.byteInLimb s!"{registerPrefix}_position")
  let countEnd := BytePrefix.boundedFragment s!"{registerPrefix}_count_end" (localWord "end")
  let validEnd := match validCount with
    | none => countEnd
    | some _ => BytePrefix.boundedFragment s!"{registerPrefix}_valid_end" (localWord "valid_end")
  let countMask := countEnd.result.zipWith start.result Expr.xor
  let validMask := validEnd.result.zipWith start.result Expr.xor
  let mut instructions := #[
    instruction s!"{registerPrefix}_end" "Exact end of the target interval"
      (.add64 targetOffset count (some false)),
    instruction s!"{registerPrefix}_limit" "Target interval ends no later than byte 32"
      (.sub64 (literal 32) (localWord "end") (some false))]
  if let some valid := validCount then
    instructions := instructions ++ #[
      instruction s!"{registerPrefix}_valid_difference" "Valid source prefix is no longer than count"
        (.sub64 count valid (some false)),
      instruction s!"{registerPrefix}_valid_end" "End of the valid target prefix"
        (.add64 targetOffset valid (some false))]
  instructions := instructions ++ source.instructions ++ positioned.instructions ++ start.instructions ++ countEnd.instructions
  if validCount.isSome then instructions := instructions ++ validEnd.instructions
  let oldLimbs := old.toArray
  let positionedLimbs := positioned.result.toArray
  let countMasks := countMask.toArray
  let validMasks := validMask.toArray
  for limb in [:4] do
    let oldValue := oldLimbs[limb]?.getD (literal 0)
    let positionedValue := positionedLimbs[limb]?.getD (literal 0)
    let overwrite := countMasks[limb]?.getD (literal 0)
    if validCount.isSome then
      instructions := instructions ++ #[
        instruction s!"{registerPrefix}_old_keep_{limb}" s!"Unchanged bytes of target limb {limb}"
          (.and64 oldValue (overwrite.xor (literal (2 ^ 64 - 1)))),
        instruction s!"{registerPrefix}_new_take_{limb}" s!"Valid copied bytes of target limb {limb}"
          (.and64 positionedValue (validMasks[limb]?.getD (literal 0)))]
    else
      instructions := instructions.push (instruction s!"{registerPrefix}_change_{limb}" s!"Changed bytes in target limb {limb}"
        (.and64 (oldValue.xor positionedValue) overwrite))
  let resultAt := fun limb =>
    if validCount.isSome then (localWord s!"old_keep_{limb}").xor (localWord s!"new_take_{limb}")
    else (oldLimbs[limb]?.getD (literal 0)).xor (localWord s!"change_{limb}")
  return {
    instructions
    assertions := source.assertions ++ positioned.assertions ++ countEnd.assertions ++
      (if validCount.isSome then validEnd.assertions else #[])
    result := ⟨resultAt 0, resultAt 1, resultAt 2, resultAt 3⟩ }

private def source (zeroFill : Bool) (sourceWords targetWords : Fin 4) : Source := Id.run do
  let old := Word256.ofPrefix "old"
  let first := Word256.ofPrefix "first"
  let second := Word256.ofPrefix "second"
  let callableName := if zeroFill then "copy_fragment" else "copy_tail"
  let arguments := old.toArray ++ first.toArray ++ second.toArray ++
    #[word "source_offset", word "target_offset", word "count"] ++
    (if zeroFill then #[word "valid_count"] else #[])
  let body := fragment "copy" old first second (word "source_offset") (word "target_offset") (word "count")
    (if zeroFill then some (word "valid_count") else none) sourceWords targetWords
  return {
    name := s!"{callableName}_source_words_{sourceWords.val}_target_words_{targetWords.val}"
    inputs := limbInputs "old" "Old target word" ++ limbInputs "first" "First source word" ++
      limbInputs "second" "Second source word" ++ #[named "source_offset" "Source byte offset below 32",
        named "target_offset" "Target byte offset below 32", named "count" "Target byte count"] ++
      (if zeroFill then #[named "valid_count" "Valid source prefix, no longer than count"] else #[])
    instructions := body.instructions, assertions := body.assertions
    outputs := body.result.toArray.mapIdx fun i value => ⟨s!"result_{i}", "Updated target word limb", value⟩
    sends := #[], receives := #[]
    callable := some ⟨callableName, arguments⟩
    returns := body.result.toArray }

def components : Array Source := Id.run do
  let mut result := #[]
  for zeroFill in #[false, true] do
    for sourceWords in (#[(0 : Fin 4), 1, 2, 3]) do
      for targetWords in (#[(0 : Fin 4), 1, 2, 3]) do
        result := result.push (source zeroFill sourceWords targetWords)
  return result

end ZkEvm.WordDsl.Copy
