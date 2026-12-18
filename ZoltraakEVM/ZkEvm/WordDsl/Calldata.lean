import ZkEvm.WordDsl.BytePrefix

/-! CALLDATALOAD reads an immutable logical slice in place. The frame
field 0x100 contains owner, byte base, byte length and source namespace.
Namespaces 0 (suspended RAM) and 2 (admitted input) are checked explicitly.
An arbitrary 256-bit index outside the slice returns zero. Missing tail
bytes are masked; inactive history pairs cancel identically.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Calldata
open StackStep

private def sourceHistory (index timestamp : Expr) (value : Word256) : Array Expr :=
  #[literal 1, word "slice_space", word "slice_owner", index, timestamp] ++ value.toArray

def aligned (alignment : Fin 4) : Source := Id.run do
  let first := Word256.ofPrefix "source_first"
  let second := Word256.ofPrefix "source_second"
  let window := WordWindow.fragment "calldata_window" first second (word "source_offset") alignment
  let prefixMask := BytePrefix.boundedFragment "calldata_prefix" (word "take")
  let minimum := (literal 32).xor (word "minimum_difference")
  let mut instructions := #[
    instruction "slice_end" "Descriptor byte base plus length must not overflow"
      (.add64 (word "slice_base") (word "slice_length") (some false)),
    instruction "valid_index" "Canonical full-width index versus slice-length comparison"
      (.lessThan (Word256.ofPrefix "stack_top").toArray
        #[word "slice_length", literal 0, literal 0, literal 0]),
    instruction "remaining" "Modular remaining length; observed only on a valid index"
      (.sub64 (word "slice_length") (word "stack_top_0") none),
    instruction "short_tail" "Canonical remaining-length-below-32 flag"
      (.lessThan #[word "remaining"] #[literal 32]),
    instruction "minimum_difference" "Select remaining length instead of 32 on a short tail"
      (.fieldMul (word "short_tail") ((word "remaining").xor (literal 32))),
    instruction "take" "Valid source prefix length, zero for an out-of-range index"
      (.fieldMul (word "valid_index") minimum),
    instruction "source_address" "Modular byte base plus index; overflow is irrelevant when invalid"
      (.add64 (word "slice_base") (word "stack_top_0") none),
    instruction "source_offset" "Source byte coordinate within its containing 32-byte cell"
      (.slice (word "source_address") 0 5),
    instruction "end_offset" "End coordinate of the valid source prefix"
      (.add64 (word "source_offset") (word "take") (some false)),
    instruction "second_active" "Canonical flag that valid source bytes cross a cell boundary"
      (.lessThan #[literal 32] #[word "end_offset"])] ++ window.instructions ++ prefixMask.instructions
  for limb in [:4] do
    instructions := instructions.push (instruction s!"calldata_result_{limb}"
      s!"Loaded calldata or zero padding, little-endian limb {limb}"
      (.and64 (window.result.toArray[limb]?.getD (literal 0))
        (prefixMask.result.toArray[limb]?.getD (literal 0))))
  instructions := instructions ++ #[
    instruction "descriptor_difference" "Previous descriptor timestamp must be strictly earlier"
      (.sub64 (word "descriptor_time") (word "clock") (some true)),
    instruction "first_is_earlier" "Canonical prior-first-source timestamp comparison"
      (.lessThan #[word "first_time"] #[word "clock"]),
    instruction "second_is_earlier" "Canonical prior-second-source timestamp comparison"
      (.lessThan #[word "second_time"] #[word "clock"]),
    instruction "first_time_difference" "Update first history only for a valid source index"
      (.fieldMul (word "valid_index") ((word "first_time").xor (word "clock"))),
    instruction "second_time_difference" "Update second history only for a crossing source prefix"
      (.fieldMul (word "second_active") ((word "second_time").xor (word "clock")))]
  let firstIndex := ((word "source_address").xor (word "source_offset")).scale (inverseBasisPower 5)
  instructions := instructions.push (instruction "second_index" "Next source cell index"
    (.add64 firstIndex (literal 1) (some false)))
  let descriptor : Word256 := ⟨word "slice_owner",word "slice_base",word "slice_length",word "slice_space"⟩
  return unary s!"opcode_CALLDATALOAD_0x35_alignment_{alignment.val}" (literal 0x35) (literal 3) {
    extraInputs := #[
      named "slice_owner" "Immutable slice source resource owner",
      named "slice_base" "Immutable slice starting byte address",
      named "slice_length" "Immutable slice byte length",
      named "slice_space" "Immutable slice source namespace, RAM 0 or input 2"] ++
      limbInputs "source_first" "First source cell" ++ limbInputs "source_second" "Second source cell" ++ #[
        named "descriptor_time" "Previous timestamp of the frame slice descriptor",
        named "first_time" "Previous timestamp of the first source cell",
        named "second_time" "Previous timestamp of the second source cell"]
    instructions
    assertions := window.assertions ++ prefixMask.assertions ++ #[
      .fieldMul (word "slice_space") ((word "slice_space").xor (literal 2)) (literal 0),
      .fieldMul (word "valid_index") ((word "first_is_earlier").xor (literal 1)) (literal 0),
      .fieldMul (word "second_active") ((word "second_is_earlier").xor (literal 1)) (literal 0)]
    result := Word256.ofPrefix "calldata_result"
    extraReceives := #[
      memory 4 (word "frame") (literal 0x100) (word "descriptor_time") descriptor,
      sourceHistory firstIndex (word "first_time") first,
      sourceHistory (word "second_index") (word "second_time") second]
    extraSends := #[
      memory 4 (word "frame") (literal 0x100) (word "clock") descriptor,
      sourceHistory firstIndex ((word "first_time").xor (word "first_time_difference")) first,
      sourceHistory (word "second_index") ((word "second_time").xor (word "second_time_difference")) second] }

def components : Array Source :=
  (#[(0 : Fin 4), 1, 2, 3]).map aligned

end ZkEvm.WordDsl.Calldata
