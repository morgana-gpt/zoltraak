import ZkEvm.WordDsl.WordWindow

/-! Decode a complete unsigned value from zero through thirty-two actual bytes.

A single two-cell window serves all four result limbs. One shared residual
shift and two whole-word selection bits handle every nonempty length; this is
not four scalar read jobs or a collection of length-specific components.
RLP integer minimality remains the responsibility of the actual header caller.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.InputUInt256
open StackStep

def arguments (owner envelopeEnd sourceStart byteLength clock : Expr) : Array Expr :=
  #[owner, envelopeEnd, sourceStart, byteLength, clock]

private def commonInputs : Array NamedWord :=
  #[named "input_owner" "Admitted immutable namespace-2 byte-image owner",
    named "envelope_end" "Exact original byte-image length",
    named "source_start" "Original first selected payload byte offset",
    named "byte_length" "Complete selected byte length, one through thirty-two in this body",
    named "clock" "Actual immutable-input read timestamp"]

def empty : Source := {
  name := "input_uint256_view_empty"
  inputs := (commonInputs.filter (fun input => input.name != "byte_length")).map (fun input =>
    if input.name = "clock" then named "clock" "Caller timestamp before the empty-view result; no cell is read"
    else input)
  instructions := #[
    instruction "empty_start_margin" "An empty view cannot start beyond the actual byte-image end"
      (.sub64 (word "envelope_end") (word "source_start") (some false)),
    instruction "clock_next" "Advance the caller clock without a resource read"
      (.add64 (word "clock") (literal 1) (some false))]
  assertions := #[]
  outputs := #[⟨"next_clock", "First clock after the empty view", word "clock_next"⟩] ++
    (Array.range 4).map (fun index =>
      ⟨s!"value_limb_{index}", "Empty unsigned value, little-endian limb", literal 0⟩)
  receives := #[], sends := #[], calls := #[]
  callable := some ⟨"input_uint256_view", arguments (word "input_owner") (word "envelope_end")
    (word "source_start") (literal 0) (word "clock")⟩
  returns := #[word "clock_next"] ++ Word256.zero.toArray }

private def secondMasked : Word256 := Word256.ofPrefix "second_masked"

private def secondHistory (timestamp : Expr) : Array Expr :=
  #[word "second_active", (word "second_active").scale 2,
    word "second_owner_masked", word "second_index_masked", timestamp] ++ secondMasked.toArray

/-- The complete checked ordinal is byte_length−1 in 0..31. Its low three
bits determine the residual shift, and its next two bits choose word moves.
Every final limb is an affine view of existing words and eight mux results.
-/
private def rightAlign (input : Word256) : Array Instruction × Word256 := Id.run do
  let wordAt := fun (values : Array Expr) index => (values[index]?).getD (literal 0)
  let mut instructions := #[
    instruction "length_byte_residue" "Low three bits of the complete nonempty length ordinal"
      (.slice (word "length_ordinal") 0 3),
    instruction "length_word_bit_0" "First whole-word bit of the complete length ordinal"
      (.slice (word "length_ordinal") 3 1),
    instruction "length_word_bit_1" "Second whole-word bit of the complete length ordinal"
      (.slice (word "length_ordinal") 4 1)]
  let results := (Array.range 4).map (fun index =>
      named s!"residual_word_{index}" s!"Residual right-aligned limb {index}") ++
    #[named "right_mask" "One residual mask shared by all four value limbs"] ++
    (Array.range 4).map (fun index =>
      named s!"right_retained_{index}" s!"Retained right-alignment limb {index}")
  instructions := instructions.push ⟨results, .shiftChain64 input.toArray
    (((word "length_byte_residue").xor (literal 7)).scale 8) .right none⟩
  let residual := (Array.range 4).map (fun index => word s!"residual_word_{index}")
  let mut oneWordStage := #[]
  for index in [:4] do
    instructions := instructions.push (instruction s!"one_word_difference_{index}"
      s!"One-word alignment contribution to limb {index}"
      (.fieldMul ((word "length_word_bit_0").xor (literal 1))
        ((wordAt residual index).xor (wordAt residual (index + 1)))))
    oneWordStage := oneWordStage.push
      ((wordAt residual index).xor (word s!"one_word_difference_{index}"))
  let mut value := #[]
  for index in [:4] do
    instructions := instructions.push (instruction s!"two_word_difference_{index}"
      s!"Two-word alignment contribution to limb {index}"
      (.fieldMul ((word "length_word_bit_1").xor (literal 1))
        ((wordAt oneWordStage index).xor (wordAt oneWordStage (index + 2)))))
    value := value.push ((wordAt oneWordStage index).xor (word s!"two_word_difference_{index}"))
  return (instructions, ⟨wordAt value 0, wordAt value 1, wordAt value 2, wordAt value 3⟩)

def nonempty (alignment : Fin 4) : Source := Id.run do
  let first := Word256.ofPrefix "first_word"
  let window := WordWindow.fragment "selected_window" first secondMasked (word "byte_offset") alignment
  let (valueInstructions, value) := rightAlign window.result
  let mut instructions := #[
    instruction "length_ordinal" "Complete byte_length minus one, without unsigned underflow"
      (.sub64 (word "byte_length") (literal 1) (some false)),
    instruction "view_end" "Complete selected byte end; unsigned overflow is forbidden"
      (.add64 (word "source_start") (word "byte_length") (some false)),
    instruction "view_end_margin" "The entire selected span fits the exact admitted byte image"
      (.sub64 (word "envelope_end") (word "view_end") (some false)),
    instruction "first_index" "Physical cell containing the selected first byte"
      (.slice (word "source_start") 5 59),
    instruction "byte_offset" "Selected start within the first physical cell"
      (.slice (word "source_start") 0 5),
    instruction "selected_end_offset" "Complete selected endpoint relative to the first physical cell"
      (.add64 (word "byte_offset") (word "byte_length") (some false)),
    instruction "second_active" "The selected span actually crosses the next physical cell"
      (.lessThan #[literal 32] #[word "selected_end_offset"]),
    instruction "second_index" "Physical cell immediately after the first"
      (.add64 (word "first_index") (literal 1) (some false)),
    instruction "second_owner_masked" "Zero owner for an inactive second-cell interaction"
      (.fieldMul (word "second_active") (word "input_owner")),
    instruction "second_index_masked" "Zero key for an inactive second-cell interaction"
      (.fieldMul (word "second_active") (word "second_index")),
    instruction "second_time_masked" "Zero an inactive previous timestamp"
      (.fieldMul (word "second_active") (word "second_time")),
    instruction "second_clock_masked" "Zero an inactive new timestamp"
      (.fieldMul (word "second_active") (word "clock")),
    instruction "first_time_difference" "The actual first-cell timestamp is strictly before this read"
      (.sub64 (word "first_time") (word "clock") (some true)),
    instruction "second_time_difference" "An active next-cell previous timestamp is strictly earlier"
      (.sub64 (word "second_time_masked") (word "clock") (some true)),
    instruction "clock_next" "Every read advances the actual caller clock without overflow"
      (.add64 (word "clock") (literal 1) (some false))]
  for limb in [:4] do
    instructions := instructions.push (instruction s!"second_masked_{limb}"
      s!"Next-cell payload limb {limb}, zero unless selected bytes cross the cell"
      (.fieldMul (word "second_active") (word s!"second_word_{limb}")))
  instructions := instructions ++ window.instructions ++ valueInstructions
  return {
    name := s!"input_uint256_view_alignment_{alignment.val}"
    inputs := commonInputs ++ limbInputs "first_word" "Actual cell containing the selected first byte" ++
      limbInputs "second_word" "Next physical cell; ignored if selected bytes do not cross" ++
      #[named "first_time" "Previous timestamp of the actual first input cell",
        named "second_time" "Previous next-cell timestamp, ignored when inactive"]
    instructions
    assertions := window.assertions.push (.range (word "length_ordinal") 5)
    outputs := #[⟨"next_clock", "First clock after the actual view read", word "clock_next"⟩] ++
      value.toArray.mapIdx (fun index result =>
        ⟨s!"value_limb_{index}", "Complete unsigned value, little-endian limb", result⟩)
    receives := #[memory 2 (word "input_owner") (word "first_index") (word "first_time") first,
      secondHistory (word "second_time_masked")]
    sends := #[memory 2 (word "input_owner") (word "first_index") (word "clock") first,
      secondHistory (word "second_clock_masked")]
    callable := some ⟨"input_uint256_view", arguments (word "input_owner") (word "envelope_end")
      (word "source_start") (word "byte_length") (word "clock")⟩
    calls := #[], returns := #[word "clock_next"] ++ value.toArray }

def components : Array Source := #[empty] ++ (List.finRange 4).toArray.map nonempty

end ZkEvm.WordDsl.InputUInt256
