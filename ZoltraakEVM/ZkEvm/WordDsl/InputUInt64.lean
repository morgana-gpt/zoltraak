import ZkEvm.WordDsl.StackStep

/-! Full unsigned decoding of a bounded actual immutable-input byte view.

The result is the big-endian value of zero through eight bytes. RLP minimality
is the responsibility of the actual header caller; this generic view reader
also permits leading-zero bytes. Empty views perform no resource interaction.
Only the fourth physical-word alignment can cross into a second input cell,
and that interaction is active exactly when the selected span crosses it.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.InputUInt64
open StackStep

def arguments (owner envelopeEnd sourceStart byteLength clock : Expr) : Array Expr :=
  #[owner, envelopeEnd, sourceStart, byteLength, clock]

private def commonInputs : Array NamedWord :=
  #[named "input_owner" "Admitted immutable namespace-2 byte-image owner",
    named "envelope_end" "Exact original byte-image length",
    named "source_start" "Original first selected payload byte offset",
    named "byte_length" "Complete selected byte length, one through eight in this body",
    named "clock" "Actual immutable-input read timestamp"]

def empty : Source := {
  name := "input_uint64_view_empty"
  inputs := (commonInputs.filter (fun input => input.name != "byte_length")).map (fun input =>
    if input.name = "clock" then named "clock" "Caller timestamp before the empty-view result; no cell is read"
    else input)
  instructions := #[
    instruction "empty_start_margin" "An empty view may start at, but never beyond, the actual image end"
      (.sub64 (word "envelope_end") (word "source_start") (some false)),
    instruction "clock_next" "The empty result advances the caller's clock without reading a cell"
      (.add64 (word "clock") (literal 1) (some false))]
  assertions := #[]
  outputs := #[⟨"next_clock", "First clock after the empty view", word "clock_next"⟩,
    ⟨"value", "The empty byte string represents unsigned zero", literal 0⟩]
  receives := #[], sends := #[], calls := #[]
  callable := some ⟨"input_uint64_view", arguments (word "input_owner") (word "envelope_end")
    (word "source_start") (literal 0) (word "clock")⟩
  returns := #[word "clock_next", literal 0] }

private def secondMasked : Word256 := Word256.ofPrefix "second_masked"

private def secondHistory (timestamp : Expr) : Array Expr :=
  #[word "second_active", (word "second_active").scale 2,
    word "second_owner_masked", word "second_index_masked", timestamp] ++ secondMasked.toArray

def nonempty (alignment : Fin 4) : Source := Id.run do
  let q := alignment.val
  let first := Word256.ofPrefix "first_word"
  let crossingAlignment := q = 3
  let currentWord := (first.toArray[3 - q]?).getD (literal 0)
  let followingWord := if crossingAlignment then secondMasked.limb3
    else (first.toArray[2 - q]?).getD (literal 0)
  let mut inputs := commonInputs ++ limbInputs "first_word" "Actual cell containing the selected first byte" ++
    #[named "first_time" "Previous timestamp of the actual first input cell"]
  let mut instructions := #[
    instruction "length_positive" "A nonempty byte view contains at least one byte"
      (.sub64 (word "byte_length") (literal 1) (some false)),
    instruction "unused_bytes" "At most eight bytes; the complete length is checked before alignment"
      (.sub64 (literal 8) (word "byte_length") (some false)),
    instruction "view_end" "Complete selected end, with unsigned overflow forbidden"
      (.add64 (word "source_start") (word "byte_length") (some false)),
    instruction "view_end_margin" "The selected byte range is contained in the exact admitted image"
      (.sub64 (word "envelope_end") (word "view_end") (some false)),
    instruction "first_index" "Physical 32-byte cell containing the first selected byte"
      (.slice (word "source_start") 5 59),
    instruction "byte_offset" "Selected first-byte coordinate inside that physical cell"
      (.slice (word "source_start") 0 5),
    instruction "byte_in_limb" "Checked residual byte position inside the public word alignment"
      (.slice (word "byte_offset") 0 3),
    instruction "first_time_difference" "The actual previous input timestamp is strictly before this read"
      (.sub64 (word "first_time") (word "clock") (some true)),
    instruction "clock_next" "Every active view read advances the actual caller clock"
      (.add64 (word "clock") (literal 1) (some false))]
  let mut receives := #[memory 2 (word "input_owner") (word "first_index")
    (word "first_time") first]
  let mut sends := #[memory 2 (word "input_owner") (word "first_index") (word "clock") first]
  if crossingAlignment then
    inputs := inputs ++ limbInputs "second_word" "Next cell, ignored unless the selected range actually crosses it" ++
      #[named "second_time" "Previous next-cell timestamp, ignored when inactive"]
    instructions := instructions ++ #[
      instruction "selected_end_offset" "Selected exclusive endpoint relative to the first physical cell"
        (.add64 (word "byte_offset") (word "byte_length") (some false)),
      instruction "second_active" "Next-cell history exists exactly when the selected span crosses byte 32"
        (.lessThan #[literal 32] #[word "selected_end_offset"]),
      instruction "second_index" "Next physical cell index, without overflow"
        (.add64 (word "first_index") (literal 1) (some false)),
      instruction "second_owner_masked" "Zero the owner of an inactive next-cell interaction"
        (.fieldMul (word "second_active") (word "input_owner")),
      instruction "second_index_masked" "Zero the key of an inactive next-cell interaction"
        (.fieldMul (word "second_active") (word "second_index")),
      instruction "second_time_masked" "Zero an inactive previous timestamp"
        (.fieldMul (word "second_active") (word "second_time")),
      instruction "second_clock_masked" "Zero an inactive new timestamp"
        (.fieldMul (word "second_active") (word "clock")),
      instruction "second_time_difference" "An active next-cell previous timestamp is strictly earlier"
        (.sub64 (word "second_time_masked") (word "clock") (some true))]
    for limb in [:4] do
      instructions := instructions.push (instruction s!"second_masked_{limb}"
        s!"Next-cell payload limb {limb}, zero unless the selected span crosses it"
        (.fieldMul (word "second_active") (word s!"second_word_{limb}")))
    receives := receives.push (secondHistory (word "second_time_masked"))
    sends := sends.push (secondHistory (word "second_clock_masked"))
  instructions := instructions ++ #[
    ⟨#[named "aligned_word" "Eight network-order bytes beginning at the actual selected start",
       named "alignment_mask" "One mask for the bounded byte funnel",
       named "alignment_retained" "Retained part of the current physical limb",
       named "alignment_fill" "Retained part of the following physical limb"],
      .shiftChain64 #[currentWord] ((word "byte_in_limb").scale 8) .left (some followingWord)⟩,
    Instruction.shift64
      (named "value" "Complete big-endian unsigned value of all selected bytes")
      (named "value_mask" "Mask for the bounded right alignment")
      (named "value_retained" "Retained selected bytes during right alignment")
      (word "aligned_word") ((word "unused_bytes").scale 8) .right]
  return {
    name := s!"input_uint64_view_alignment_{q}"
    inputs, instructions
    assertions := #[.equal (word "byte_offset")
      ((literal (8 * q)).xor (word "byte_in_limb"))]
    outputs := #[⟨"next_clock", "First clock after the actual view read", word "clock_next"⟩,
      ⟨"value", "Full decoded unsigned value, without low-bit projection", word "value"⟩]
    receives, sends, calls := #[]
    callable := some ⟨"input_uint64_view", arguments (word "input_owner") (word "envelope_end")
      (word "source_start") (word "byte_length") (word "clock")⟩
    returns := #[word "clock_next", word "value"] }

def components : Array Source := #[empty] ++
  (List.finRange 4).toArray.map nonempty

end ZkEvm.WordDsl.InputUInt64
